//! Um pedido do Hub para rodar um programa liberado: confere, mostra o cartão, espera a confirmação do dono, roda e
//! devolve código de saída e saída limitada. Sem confirmação explícita, nada roda.
use super::super::state::{Home, HubLink};
use super::super::wire::{HubError, Session};
use super::super::{abort_job, audit_refusal, crash_point, finish, policy, same_binding};
use super::{Decision, Prompt, approval_code, card, plan, processo, ready, unchanged};
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

const SLICE: Duration = Duration::from_secs(5);
const MARGIN: Duration = Duration::from_secs(3);

pub async fn handle(s: &mut Session, home: &Home, link: &HubLink, job: &Value, prompt: &mut Prompt) -> Result<()> {
    let id = job["jobId"].as_str().unwrap_or_default().to_owned();
    let lease = job["leaseToken"].as_str().unwrap_or_default().to_owned();
    let step = |state: &str| json!({"jobId":id,"leaseToken":lease,"state":state});
    let closed = |outcome: &str, code: &str, message: &str, decided: &str, seq: u64| json!({"jobId":id,"leaseToken":lease,"outcome":outcome,"code":code,"message":message,"decidedBy":decided,"auditSeq":seq});
    let granted = home.authorized()?.programs;
    let mut run = match plan(&job["spec"], &granted, policy::home_dir().as_deref(), job["execTimeoutMs"].as_u64()) {
        Ok(run) => run,
        Err(r) => {
            println!("pedido {id} RECUSADO ({}): {}", r.code, r.message);
            let seq = audit_refusal(home, link, &id, &json!({"code":r.code,"program":job["spec"]["program"]}))?;
            return finish(s, home, link, &id, closed("refused", r.code, &r.message, "none", seq)).await;
        }
    };
    {
        let _lock = home.lock()?;
        same_binding(home, link)?;
        home.mark_running(&id, &lease, "program", &job["spec"], false)?;
        home.audit(
            &id,
            "intent",
            &json!({"program":run.grant.name,"path":run.grant.path,"sha256":run.grant.sha256,"args":run.args.len(),"cwd":run.cwd}),
        )?;
    }
    let window = Duration::from_millis(job["approvalMs"].as_u64().unwrap_or(0)).saturating_sub(MARGIN);
    let code = approval_code();
    prompt.drain();
    println!("{}", card(&run, &job["origin"], &code, window.as_secs()));
    prompt.show(
        &code,
        &json!({"programa":run.grant.name,"caminho":run.grant.path,"sha256":run.grant.sha256,"argumentos":run.args,
            "pasta":run.cwd,"tempoMaximoS":run.timeout.as_secs(),"bot":job["origin"]["botName"],
            "motivo":job["origin"]["reason"],"expiraEm":crate::store::now_ms().saturating_add(i64::try_from(window.as_millis()).unwrap_or(i64::MAX))}),
    );
    let deadline = tokio::time::Instant::now() + window;
    let decision = loop {
        match s.call("executorUpdate", step("awaiting_approval"), Duration::from_secs(20)).await {
            Ok(_) => {}
            Err(e) if e.downcast_ref::<HubError>().is_some_and(HubError::terminal) => {
                println!("pedido {id} encerrado pelo Hub ({e:#}); nada rodou");
                prompt.close();
                abort_job(home, link, &id, "encerrado pelo Hub antes da confirmação")?;
                return Ok(());
            }
            Err(e) => {
                prompt.close();
                return Err(e);
            }
        }
        if let Some(decision) = prompt.next(&code, deadline, SLICE).await {
            break decision;
        }
    };
    prompt.close();
    let denial = match decision {
        Decision::Approved => None,
        Decision::Denied => Some(("denied", "denied", "o dono negou neste computador; nada rodou", "click")),
        Decision::Expired => {
            Some(("expired", "approval_expired", "sem confirmação do dono no prazo; nada rodou", "none"))
        }
        Decision::Unavailable => Some((
            "refused",
            "approval_unavailable",
            "este computador não tem como pedir a confirmação do dono (app de desktop fechado; o terminal só confirma em computador sem interface gráfica); nada rodou",
            "none",
        )),
    };
    if let Some((outcome, code, message, decided)) = denial {
        println!("pedido {id}: {message}");
        let seq = {
            let _lock = home.lock()?;
            same_binding(home, link)?;
            home.audit(&id, outcome, &json!({"code":code}))?
        };
        return finish(s, home, link, &id, closed(outcome, code, message, decided, seq)).await;
    }
    println!("pedido {id}: confirmado por você");
    if let Err(r) = ready(&mut run) {
        println!("pedido {id} RECUSADO ({}): {}", r.code, r.message);
        let seq = audit_refusal(home, link, &id, &json!({"code":r.code}))?;
        return finish(s, home, link, &id, closed("refused", r.code, &r.message, "none", seq)).await;
    }
    match s.call("executorUpdate", step("start"), Duration::from_secs(20)).await {
        Ok(ok) if ok["go"] == true => {}
        Ok(_) => {
            println!("pedido {id} não iniciado: o Hub não liberou o start");
            abort_job(home, link, &id, "start sem liberação")?;
            return Ok(());
        }
        Err(e) if e.downcast_ref::<HubError>().is_some_and(HubError::terminal) => {
            println!("pedido {id} não iniciado: {e:#}");
            abort_job(home, link, &id, "start negado pelo Hub")?;
            return Ok(());
        }
        Err(e) => return Err(e),
    }
    let still = {
        let _lock = home.lock()?;
        same_binding(home, link)?;
        let allowed = home.authorized()?.programs.contains(&run.grant);
        let fresh = unchanged(&run.grant);
        if allowed && fresh.is_ok() {
            home.mark_writing(&id)?;
            Ok(())
        } else {
            let (code, message) = fresh.err().map_or(
                ("program_not_allowed", "a liberação do programa foi retirada antes de rodar; nada rodou".to_owned()),
                |r| (r.code, r.message),
            );
            Err((home.audit(&id, "failed", &json!({"code":code}))?, code, message))
        }
    };
    if let Err((seq, code, message)) = still {
        return finish(s, home, link, &id, closed("failed", code, &message, "click", seq)).await;
    }
    crash_point("before_spawn");
    let env = processo::lean_env(|k| std::env::var_os(k));
    let ran = processo::run(Path::new(&run.grant.path), &run.args, &run.cwd, &env, run.timeout).await;
    let result = match ran {
        Ok(out) => {
            let event = if out.timed_out { "timeout" } else { "ran" };
            let seq = {
                let _lock = home.lock()?;
                same_binding(home, link)?;
                home.audit(&id, event, &json!({"exitCode":out.exit_code}))?
            };
            println!("pedido {id}: {event} (código de saída {:?})", out.exit_code);
            let mut result = json!({"jobId":id,"leaseToken":lease,"outcome":"done","decidedBy":"click","auditSeq":seq,
                "exitCode":out.exit_code,"stdout":out.stdout,"stderr":out.stderr,
                "program":{"name":run.grant.name,"path":run.grant.path,"sha256":run.grant.sha256},"cwd":run.cwd});
            if out.timed_out {
                result["outcome"] = json!("unknown");
                result["code"] = json!("timeout");
                result["message"] = json!(format!(
                    "passou de {} s e foi encerrado com os processos filhos; pode ter feito parte do trabalho",
                    run.timeout.as_secs()
                ));
            }
            if out.stdout_truncated || out.stderr_truncated {
                result["truncated"] = json!({"stdout":out.stdout_truncated,"stderr":out.stderr_truncated});
            }
            fit(&mut result);
            result
        }
        Err(processo::Failed::NotStarted(e)) => {
            let seq = {
                let _lock = home.lock()?;
                same_binding(home, link)?;
                home.audit(&id, "failed", &json!({"code":"spawn_failed"}))?
            };
            closed("failed", "spawn_failed", &format!("o programa não iniciou: {e}"), "click", seq)
        }
        Err(processo::Failed::AfterStart(e)) => {
            let seq = {
                let _lock = home.lock()?;
                same_binding(home, link)?;
                home.audit(&id, "unknown", &json!({"code":"failed_after_start"}))?
            };
            closed(
                "unknown",
                "failed_after_start",
                &format!("o programa iniciou e foi encerrado por erro: {e}; pode ter feito parte do trabalho"),
                "click",
                seq,
            )
        }
    };
    finish(s, home, link, &id, result).await
}

/// O Hub recusa resultado acima de 40 KiB serializado: saída com muitos caracteres escapados encolhe até caber.
pub fn fit(result: &mut Value) {
    const ROOM: usize = crate::computers::MAX_RESULT - 1024;
    while serde_json::to_vec(result).map_or(0, |v| v.len()) > ROOM {
        let key = if result["stdout"].as_str().map_or(0, str::len) >= result["stderr"].as_str().map_or(0, str::len) {
            "stdout"
        } else {
            "stderr"
        };
        let text = result[key].as_str().unwrap_or_default();
        if text.is_empty() {
            return;
        }
        let mut end = text.len() / 2;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        result[key] = json!(text[..end].to_owned());
        if !result["truncated"].is_object() {
            result["truncated"] = json!({});
        }
        result["truncated"][key] = json!(true);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_result_full_of_escaped_characters_is_shrunk_to_fit_the_hub_limit() {
        let mut result = json!({"outcome":"done","stdout":"\u{1}".repeat(16 * 1024),"stderr":"x".repeat(8 * 1024)});
        fit(&mut result);
        assert!(serde_json::to_vec(&result).unwrap().len() <= crate::computers::MAX_RESULT);
        assert_eq!(result["truncated"]["stdout"], true);
        let mut small = json!({"outcome":"done","stdout":"ok","stderr":""});
        fit(&mut small);
        assert_eq!(small, json!({"outcome":"done","stdout":"ok","stderr":""}));
    }
}
