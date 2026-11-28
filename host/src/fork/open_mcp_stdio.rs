use super::{Hub, LocalStart, Mediation, OpenMediation, rule};
use crate::{
    LockExt,
    fork::{
        conectores::{catalogo_local::Processo, mcp_version::Perfil},
        microsoft_graph::Bridge,
        spaces::connector_forward,
    },
    guard_hub::mcp::{
        http,
        stdio::{Frame, Frames},
    },
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    future::poll_fn,
    sync::{Arc, atomic::Ordering},
    task::{Poll, ready},
    time::Duration,
};
use tokio::process::{ChildStdin, ChildStdout};

pub(super) fn validate_call_size(mut frame: Value) -> Result<()> {
    frame["id"] = Value::String(uuid::Uuid::nil().to_string());
    wire_bytes(&frame).map(|_| ())
}

fn wire_bytes(frame: &Value) -> Result<Vec<u8>> {
    let mut wire = serde_json::to_vec(frame)?;
    wire.push(b'\n');
    ensure!(wire.len() <= libc::PIPE_BUF, "Pedido MCP acima do limite atômico");
    Ok(wire)
}

pub(super) struct Session<'a> {
    pub(super) mediation: OpenMediation<'a>,
    input: ChildStdin,
    output: Frames<ChildStdout>,
    bridge: Option<Box<Bridge>>,
    _process: Processo,
}

impl<'a> Session<'a> {
    pub(super) async fn new(hub: &Arc<Hub>, mut mediation: OpenMediation<'a>, approval: LocalStart) -> Result<Self> {
        let hub = hub.clone();
        let intent = mediation.intent.clone();
        let expected = mediation.saved.clone();
        let proof = approval.clone();
        let bridge = if let Some(tipo) = crate::market::microsoft_device::Conta::de(&expected) {
            let hub = hub.clone();
            let intent = intent.clone();
            let expected = expected.clone();
            let proof = proof.clone();
            let call = approval.call.as_ref().map(|(params, _)| params);
            Some(
                Bridge::start(
                    call,
                    matches!(tipo, crate::market::microsoft_device::Conta::Trabalho),
                    move |use_token| {
                        intent.with_open_preflight(
                            &hub,
                            &expected,
                            || {
                                let boundary = hub.store.memory_boundary.locked();
                                let (params, _) = proof.call.as_ref().context("Chamada Microsoft não aprovada")?;
                                rule(&hub, &proof.card.bot_id, &expected.id, params)?;
                                Ok(boundary)
                            },
                            |db, current| {
                                proof.check(db, current)?;
                                ensure!(current.oauth == expected.oauth, "Credencial Microsoft mudou durante a sessão");
                                crate::market::microsoft_device::conferir_prazo(current)?;
                                let oauth = current.oauth.as_ref().context("Login Microsoft ausente")?;
                                use_token(&oauth.access_token);
                                Ok(())
                            },
                        )
                    },
                    #[cfg(test)]
                    mediation.endpoint.clone(),
                )
                .await?,
            )
        } else {
            None
        };
        let child_bridge = bridge.as_ref().map(|b| (b.url.clone(), b.key.clone(), b.stop.clone()));
        let mut process = Processo::iniciar(
            &mediation.saved,
            move |prepared| {
                intent.with_open_preflight(
                    &hub,
                    &expected,
                    || {
                        let boundary = hub.store.memory_boundary.locked();
                        if let Some((params, _)) = &proof.call {
                            rule(&hub, &proof.card.bot_id, &expected.id, params)?;
                        }
                        Ok(boundary)
                    },
                    |db, current| {
                        proof.check(db, current)?;
                        let prepared = if let Some(tipo) = crate::market::microsoft_device::Conta::de(current) {
                            let (url, key, stop) = child_bridge.as_ref().context("Ponte Microsoft ausente")?;
                            ensure!(current.oauth == expected.oauth, "Credencial Microsoft mudou antes da sessão");
                            hub.store.microsoft_graph.register(&current.id, stop);
                            prepared.microsoft(current, tipo, url, key)?
                        } else {
                            prepared
                        };
                        prepared
                            .spawn(|| {
                                proof.check(db, current)?;
                                crate::market::microsoft_device::conferir_prazo(current)
                            })
                            .context("Não foi possível iniciar o MCP do catálogo")
                    },
                )
            },
            #[cfg(test)]
            mediation.artifact_root,
        )
        .await?;
        mediation.local_start = Some(approval);
        mediation.secret(&process.home().to_string_lossy());
        if let Some(bridge) = &bridge {
            mediation.secret(&bridge.key);
            mediation.secret(&bridge.url);
        }
        let (input, output) = process.pipes()?;
        let output = if crate::market::microsoft_device::Conta::de(&mediation.saved).is_some() {
            Frames::with_limit(output, crate::guard_hub::mcp::MICROSOFT_LIST_LIMIT)
        } else {
            Frames::new(output)
        };
        Ok(Self { mediation, input, output, bridge: bridge.map(Box::new), _process: process })
    }

    pub(super) async fn exchange(&mut self, mut frame: Value) -> Result<Option<Value>> {
        let mcp_method = http::method(&frame)?.to_owned();
        let id = uuid::Uuid::new_v4().to_string();
        let notification = mcp_method == "notifications/initialized";
        if !notification {
            frame["id"] = Value::String(id.clone());
        }
        let wire = wire_bytes(&frame)?;
        let mediation = &mut self.mediation;
        let input = &mut self.input;
        tokio::time::timeout(
            Duration::from_secs(30),
            poll_fn(|cx| {
                let (generation, sent) = mediation.authorize_send(&frame, &mcp_method, || {
                    let sent = connector_forward::poll_commit(input, cx, &wire);
                    if matches!(sent, Poll::Ready(Ok(())))
                        && mcp_method == "tools/call"
                        && let Some(bridge) = &self.bridge
                    {
                        bridge.armed.store(true, Ordering::Release);
                    }
                    sent
                })?;
                ready!(sent)?;
                mediation.record_send(&mcp_method, generation);
                Poll::Ready(Ok::<(), anyhow::Error>(()))
            }),
        )
        .await??;
        if notification {
            return Ok(None);
        }
        let ids = [serde_json::to_string(&id)?];
        let read = tokio::time::timeout(Duration::from_secs(60), self.output.read(&ids));
        let read = if let Some(bridge) = &self.bridge {
            tokio::select! {
                biased;
                () = bridge.stopped() => anyhow::bail!("Ponte Microsoft desconectada"),
                read = read => read,
            }
        } else {
            read.await
        };
        let response = match read?? {
            Some(Frame::Message(response))
                if response["jsonrpc"] == "2.0"
                    && response["id"] == id
                    && response.get("method").is_none()
                    && (response.get("result").is_some() != response.get("error").is_some()) =>
            {
                response
            }
            Some(_) => {
                mediation.observe(json!({}), "invalid").await?;
                anyhow::bail!("Resposta MCP inválida ou não correlacionada");
            }
            None => anyhow::bail!("Resposta MCP ausente"),
        };
        let version = (mcp_method == "initialize").then(|| Perfil::BridgeLegacy.resultado(&response["result"]));
        let observed = mediation.observe(response, &mcp_method).await?;
        if let Some(version) = version {
            version.ok().context("Versão MCP inválida")?;
        }
        Ok(observed)
    }
}
