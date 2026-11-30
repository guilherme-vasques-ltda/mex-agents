// Modified from Codync v2.20.3 (Apache-2.0, github.com/leepokai/Codync); see MODIFICACOES.md.
//! Bot and chat methods: roster, messages, uploads, memory, routines and the bots' own MCP calls.

use super::devices::Caller;
use super::str_arg;
use crate::LockExt;
use crate::agent::bot::Cmd;
use crate::hub::Hub;
use crate::store::{EntryKind, Lane};
use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::ops::ControlFlow;
use std::sync::Arc;

pub(super) async fn call(
    hub: &Arc<Hub>,
    caller: &Caller,
    method: &str,
    b: Value,
    engine_authority: Option<&crate::fork::engine_setup::access::Authority>,
    execution: Option<&crate::fork::sessoes::ExecutionRef>,
) -> Result<ControlFlow<Value, Value>> {
    // I-023: o resultado da execução não espera o ator segurando o `team_lock`; E1 é a captura do vínculo.
    if method == "routineCall" && b["name"] == crate::fork::rotina_resultado::TOOL {
        let execution = execution.ok_or_else(|| anyhow!("chamada vencida: execução ausente"))?;
        let bot = str_arg(&b, "botId")?;
        return Ok(ControlFlow::Break(
            crate::fork::rotina_resultado::call(hub, bot, &b["arguments"], execution).await?,
        ));
    }
    // Edições de rotinas não podem entrar no snapshot de uma mudança concorrente da Donna.
    let _routine_guard = if matches!(
        method,
        "saveRoutine"
            | "duplicateRoutine"
            | "setRoutineEnabled"
            | "deleteRoutine"
            | "runRoutine"
            | "routineWebhook"
            | "routineCall"
            | "setRoutinesPaused"
    ) {
        let guard = hub.store.travar_equipe().await;
        if crate::fork::autoridade::Autoridade::de_requisicao(caller).is_none() {
            crate::chat::manage::recover_live(hub);
        }
        Some(guard)
    } else {
        None
    };
    crate::fork::sessoes::bindings::recheck_optional(hub, execution)?;
    let read_result = matches!(method, "memoryCall" | "teamCall")
        && matches!(b["name"].as_str(), Some("search_memory" | "read_memory" | "list_bots" | "my_team_chain"));
    let result = match method {
        "routinesPause" => hub.routines.pause_state(),
        "setRoutinesPaused" => {
            hub.routines.set_paused(&hub.store, b["paused"].as_bool().context("paused is required")?)?
        }
        "routineSchedule" => crate::routines::Routines::schedule_preview_pt(&b, crate::store::now_ms())?,
        "routines" => hub.routines.list(str_arg(&b, "botId")?),
        "routinesOverview" => hub.routines.overview(&hub.store, &b)?,
        "routineTeams" => crate::routines::Routines::teams_in_space(
            &hub.store,
            b["spaceId"].as_str().unwrap_or(crate::fork::spaces::PERSONAL),
        )?,
        "saveRoutine" => hub.routines.save(hub, str_arg(&b, "botId")?, &b)?,
        "duplicateRoutine" => hub.routines.duplicate(hub, str_arg(&b, "botId")?, str_arg(&b, "id")?)?,
        "setRoutineEnabled" => hub.routines.set_enabled(
            &hub.store,
            str_arg(&b, "botId")?,
            str_arg(&b, "id")?,
            b["enabled"].as_bool().context("enabled is required")?,
        )?,
        "deleteRoutine" => hub.routines.remove(&hub.store, str_arg(&b, "botId")?, str_arg(&b, "id")?)?,
        // Banco ocupado por outra tarefa do Hub: espera curta e repete (a reserva manual é idempotente).
        "runRoutine" => {
            let (bot, id) = (str_arg(&b, "botId")?, str_arg(&b, "id")?);
            crate::fork::atividades::store::retry_store_busy(|| {
                hub.routines.enqueue(&hub.store, bot, id, json!({"source":"test"}), None, true)
            })
            .await?
        }
        "routineWebhook" => hub.routines.credentials(
            hub,
            str_arg(&b, "botId")?,
            str_arg(&b, "id")?,
            b["rotate"].as_bool().unwrap_or(false),
        )?,
        "routineCall" => crate::routines::call_invoked_in_execution(
            hub,
            str_arg(&b, "botId")?,
            str_arg(&b, "name")?,
            &b["arguments"],
            execution.ok_or_else(|| anyhow!("chamada vencida: execução ausente"))?,
            b.get("invocation").map(|v| v.as_str().context("routine_creation_invocation_invalid")).transpose()?,
        )?,
        "memoryCall" => {
            let (bot, name) = (str_arg(&b, "botId")?, str_arg(&b, "name")?);
            if matches!(name, "search_history" | "open_history") {
                // Só o servidor da sessão principal do bot lê o histórico privado (D229-6).
                crate::chat::memory::history_call_in_execution(
                    hub,
                    bot,
                    name,
                    &b["arguments"],
                    b["sessionSlot"].as_str(),
                    execution,
                )
                .await?
            } else {
                crate::chat::memory::tool_call_in_execution(hub, bot, name, &b["arguments"], execution).await?
            }
        }
        "chatCall" => {
            let (bot, name) = (str_arg(&b, "botId")?, str_arg(&b, "name")?);
            if crate::chat::profile::TOOLS.contains(&name) {
                crate::chat::profile::call(hub, bot, name, &b["arguments"]).await?
            } else {
                crate::chat::outbox::call(hub, bot, name, &b["arguments"], execution).await?
            }
        }
        "teamCall" => {
            crate::chat::team::call_in_execution(
                hub,
                str_arg(&b, "botId")?,
                str_arg(&b, "name")?,
                &b["arguments"],
                execution,
            )
            .await?
        }
        "taskCall" => {
            crate::fork::tarefas::call_in_execution(
                hub,
                str_arg(&b, "botId")?,
                str_arg(&b, "name")?,
                &b["arguments"],
                execution,
            )
            .await?
        }
        "manageCall" => {
            crate::chat::manage::call_in_execution(
                hub,
                str_arg(&b, "botId")?,
                str_arg(&b, "name")?,
                &b["arguments"],
                execution,
            )
            .await?
        }
        "history" => {
            let bot = str_arg(&b, "botId")?;
            let before = b["beforeSeq"].as_i64().unwrap_or(i64::MAX);
            let limit = b["limit"].as_i64().unwrap_or(100).clamp(1, 500);
            let session = crate::fork::sessoes::api::history_session(hub, bot, &b)?;
            let session = session.or_else(|| crate::environment::Environment::is_open().then_some(bot));
            let entries = if caller.is_web_chat()
                && let Some(proof) = b.get("sendReceipt")
            {
                super::fork_web_chat::receipt(hub, bot, session.unwrap_or(bot), proof)?
            } else if caller.is_web_chat() {
                hub.store.web_history(bot, session, before, limit)?
            } else {
                hub.store.history_in_session(bot, session, before, limit)?
            };
            json!({"entries": entries})
        }
        // Notices between a bot and one peer (the newest 200), for the read-only bot conversation sheet.
        "botConversation" => {
            json!({"entries": hub.store.bot_conversation(str_arg(&b, "botId")?, str_arg(&b, "peerId")?, 200)?})
        }
        "teamSettings" => {
            let value = serde_json::to_value(hub.store.team_settings()?)?;
            if let Some(authority) = engine_authority {
                authority.require_current(hub)?;
            }
            value
        }
        "setTeamSettings" => {
            let _guard = hub.store.team_lock.lock().await;
            crate::chat::manage::recover_live(hub);
            // D397: o app não escolhe nem troca a principal.
            crate::fork::donna_fixa::check_primary_change(&hub.store, &b)?;
            let tower_change = crate::fork::control_tower::primary_change(hub, &b)?;
            for cfg in hub.store.set_team_settings(&b)? {
                if let Err(error) = hub.send_cmd(&cfg.id, Cmd::Reconfigure(Box::new(cfg.clone()))) {
                    tracing::warn!(%error, bot = %cfg.id, "team settings saved; actor reconfiguration pending restart");
                }
                if let Err(error) = hub.send_cmd(&cfg.id, Cmd::RefreshTools) {
                    tracing::warn!(%error, bot = %cfg.id, "team tools refresh pending restart");
                }
                hub.emit_bot(&cfg.id);
            }
            tower_change.publish(hub);
            serde_json::to_value(hub.store.team_settings()?)?
        }
        "undoTeamChange" => crate::chat::manage::undo(hub, str_arg(&b, "entryId")?).await?,
        "undoAccessGrant" => crate::fork::open_access::undo(hub, caller, &b)?,
        "createBot" => {
            let owner = crate::fork::autoridade::Autoridade::capturar(hub, caller)?;
            crate::fork_avatars::validate_patch(&b)?;
            let mut b = b;
            // c1: condição e autoridade originais antes de qualquer fila.
            let skills = crate::fork::skill_selection::CreationSelection::capture(hub, caller, &mut b)?;
            // MX-264/C: `skills` ausente/nulo deixa o Hub aplicar os padrões de
            // bots novos; uma lista (mesmo vazia) é escolha explícita do dono.
            let skills_explicitos = b.get("skills").is_some_and(|v| !v.is_null());
            let guard = hub.store.team_lock.clone().lock_owned().await;
            crate::chat::manage::recover_live(hub);
            // Only a bot's `create_bot` records who made one.
            b["createdBy"] = Value::Null;
            let permission_chosen = b.get("permission").is_some() && b["permissionChosenByUser"] == true;
            b["permissionChosenByUser"] = permission_chosen.into();
            if !permission_chosen {
                b["permission"] = serde_json::to_value(hub.store.team_settings()?.permission)?;
            }
            if let Some(authority) = engine_authority {
                authority.require_current(hub)?;
            }
            let cfg = crate::agent::new_bot::with_defaults(hub, b).await?;
            let authority = engine_authority.cloned();
            let hub = hub.clone();
            json!({"bot": tokio::task::spawn_blocking(move || {
                let _guard = guard;
                // MX-264/C: padrão "novos bots já vêm com…" (só skills; D91 segue
                // para conectores/contas). Sem seleção explícita, soma os padrões
                // instalados; bots de ferramenta/Times não passam por aqui.
                let (cfg, skills) = crate::fork::extensoes_em_todos::padroes_novos_bot(
                    &hub, &owner, cfg, skills, skills_explicitos,
                );
                hub.create_bot_authorized(cfg, authority.as_ref(), skills.as_ref(), Some(&owner))
            })
            .await??})
        }
        "updateBot" => {
            #[cfg(target_os = "macos")]
            if b.get(crate::screen::fork_mac_local::FIELD).is_some() {
                return crate::screen::fork_mac_local::update_consent(hub, caller, b).map(ControlFlow::Break);
            }
            if b.get(crate::fork::open_command_settings::FIELD).is_some() {
                return crate::fork::open_command_settings::update(hub, caller, b).map(ControlFlow::Break);
            }
            // c1: intenção tipada de uma célula; captura antes de team_lock, sem recaptura.
            if let Some(selection) = crate::fork::skill_selection::Selection::capture(hub, caller, &b)? {
                let guard = hub.store.team_lock.clone().lock_owned().await;
                crate::chat::manage::recover_live(hub);
                let hub = hub.clone();
                return Ok(ControlFlow::Break(json!({"bot": tokio::task::spawn_blocking(move || {
                    let _guard = guard;
                    selection.commit(&hub)
                })
                .await??})));
            }
            // D368: autoridade ORIGINAL antes da fila; a escrita a reconfere dentro da transação.
            let owner = crate::fork::autoridade::Autoridade::capturar(hub, caller)?;
            let guard = hub.store.team_lock.clone().lock_owned().await;
            crate::chat::manage::recover_live(hub);
            if let Some(authority) = engine_authority {
                authority.require_current(hub)?;
            }
            let authority = engine_authority.cloned();
            let hub = hub.clone();
            json!({"bot": tokio::task::spawn_blocking(move || { let _guard = guard; hub.update_bot_desde(&b, authority.as_ref(), Some(&owner), crate::hub::BaseDasContas::App) }).await??})
        }
        // The roster as the user dragged it, top first.
        "reorderBots" => {
            let guard = hub.store.team_lock.clone().lock_owned().await;
            crate::chat::manage::recover_live(hub);
            let ids: Vec<String> = serde_json::from_value(b["ids"].clone()).context("ids is required")?;
            let hub = hub.clone();
            tokio::task::spawn_blocking(move || {
                let _guard = guard;
                hub.reorder_bots(&ids)
            })
            .await??;
            json!({})
        }
        "deleteBot" => {
            let bot = str_arg(&b, "botId")?;
            {
                let _guard = hub.store.travar_equipe().await;
                crate::chat::manage::recover_live(hub);
                hub.delete_bot(bot)?;
            }
            json!({})
        }
        "markRead" => {
            hub.mark_read_authorized(
                str_arg(&b, "botId")?,
                crate::fork::autoridade::Autoridade::de_requisicao(caller),
            )?;
            json!({})
        }
        // One chunk of a file for a later `send` (`attachments`); base64 `data` at `offset`.
        "upload" => {
            use base64::Engine as _;
            let row = hub.store.bot(str_arg(&b, "botId")?)?.filter(|r| !r.deleted);
            let root = crate::chat::uploads::root(&row.ok_or_else(|| anyhow!("unknown bot"))?.config);
            let (id, name) = (str_arg(&b, "uploadId")?.to_owned(), str_arg(&b, "name")?.to_owned());
            let data =
                base64::engine::general_purpose::STANDARD.decode(str_arg(&b, "data")?).context("invalid data")?;
            let (offset, done) = (b["offset"].as_u64().unwrap_or(0), b["done"] == true);
            let authority = crate::fork::autoridade::Autoridade::de_requisicao(caller).cloned();
            let hub = hub.clone();
            let (attachment, needs_password) = tokio::task::spawn_blocking(move || {
                #[cfg(test)]
                crate::fork::sessoes::call_tests::before_effect(&hub.store, "upload_write");
                crate::fork::autoridade::Autoridade::no_efeito(&hub, authority.as_ref(), || Ok(()))?;
                let attachment = crate::chat::uploads::append(&root, &id, &name, offset, &data, done)?;
                let needs_password = attachment.is_some() && crate::chat::uploads::needs_password(&root, &id);
                anyhow::Ok((attachment, needs_password))
            })
            .await??;
            if needs_password {
                json!({"attachment": attachment, "needsPassword": true})
            } else {
                json!({"attachment": attachment})
            }
        }
        // Senha de um PDF anexado, digitada no campo do app: o Hub prepara o PDF de novo com ela e a descarta.
        // A senha nunca vai ao motor, ao modelo, ao log nem ao disco. Resposta: `{code, needsPassword}`.
        "unlockUpload" => {
            let mut b = b;
            let password = zeroize::Zeroizing::new(match b.get_mut("password").map(Value::take) {
                Some(Value::String(password)) => password,
                _ => anyhow::bail!("missing password"),
            });
            let bot = str_arg(&b, "botId")?.to_owned();
            let row = hub.store.bot(&bot)?.filter(|r| !r.deleted);
            let root = crate::chat::uploads::root(&row.ok_or_else(|| anyhow!("unknown bot"))?.config);
            let id = str_arg(&b, "uploadId")?.to_ascii_lowercase();
            uuid::Uuid::parse_str(&id).context("invalid upload")?;
            let authority = crate::fork::autoridade::Autoridade::de_requisicao(caller).cloned();
            let hub = hub.clone();
            let (code, needs_password) = tokio::task::spawn_blocking(move || {
                use crate::fork::autoridade::Autoridade;
                Autoridade::no_efeito(&hub, authority.as_ref(), || Ok(()))?;
                let (path, _) = crate::chat::uploads::resolve(&root, &id)?;
                anyhow::ensure!(crate::chat::fork_attachments::needs_password(&path), "anexo sem senha pendente");
                anyhow::ensure!(
                    crate::chat::fork_attachments::unlock_attempt(&id),
                    "too many password attempts; wait a few minutes"
                );
                let (code, prepared) = crate::chat::fork_attachments::unlock(&path, &password)?;
                drop(password);
                if let Some(prepared) = prepared {
                    crate::chat::fork_attachments::save_unlocked(&hub, &bot, &path, &prepared, authority.as_ref())?;
                    return anyhow::Ok((code, false));
                }
                anyhow::Ok((code, true))
            })
            .await??;
            json!({"code": code, "needsPassword": needs_password})
        }
        // A sent file, back in chunks (chat previews on other devices).
        "readUpload" => {
            use base64::Engine as _;
            let row = hub.store.bot(str_arg(&b, "botId")?)?.filter(|r| !r.deleted);
            let root = crate::chat::uploads::root(&row.ok_or_else(|| anyhow!("unknown bot"))?.config);
            let id = str_arg(&b, "uploadId")?.to_owned();
            let offset = b["offset"].as_u64().unwrap_or(0);
            let (data, size) =
                tokio::task::spawn_blocking(move || crate::chat::uploads::read(&root, &id, offset, 384 * 1024))
                    .await??;
            json!({"data": base64::engine::general_purpose::STANDARD.encode(data), "size": size})
        }
        "send" => {
            let mailbox = crate::fork::mailbox::current();
            let mailbox_authority = mailbox.as_ref().map(|delivery| delivery.effect_authority()).transpose()?;
            let request_authority = crate::fork::autoridade::Autoridade::de_requisicao(caller);
            let effect_authority = mailbox_authority.as_ref().or(request_authority);
            let bot = str_arg(&b, "botId")?;
            if caller.is_web_chat() && b.get("retryEntryId").is_some() {
                let cfg = hub.store.bot(bot)?.filter(|r| !r.deleted).ok_or(super::Forbidden)?.config;
                let entry = super::fork_web_chat::retry_turn(hub, caller, &cfg, bot, &b)?;
                return Ok(ControlFlow::Break(json!({"entry":entry})));
            }
            let text = b["text"].as_str().unwrap_or_default().trim();
            let uploads: Vec<&str> =
                b["attachments"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            if text.is_empty() && uploads.is_empty() {
                bail!("empty message");
            }
            let nonce = b["clientNonce"].as_str().unwrap_or_default();
            let row = hub.store.bot(bot)?.filter(|r| !r.deleted).ok_or_else(|| anyhow!("unknown bot"))?;
            // A rodada do grupo e os turnos dos membros correm sem a guarda da sessão: negado com vínculo.
            if row.config.is_group() {
                crate::fork::sessao_clerk::negar_sem_corte(hub, caller, "send")?;
            }
            let sweep_fence = (!uploads.is_empty()).then(crate::chat::fork_attachments::sending);
            let mut attachments = Vec::new();
            if !uploads.is_empty() {
                let root = crate::chat::uploads::root(&row.config);
                for id in uploads {
                    attachments.push(crate::chat::uploads::resolve(&root, id)?.1);
                }
                #[cfg(test)]
                crate::fork::sessoes::call_tests::before_effect(&hub.store, "send_attachments");
            }
            let quoted = b["replyTo"].as_str().filter(|id| !id.is_empty());
            let session = b["sessionId"].as_str().filter(|id| *id != bot);
            let intent = crate::store::send_intent(text, &attachments, quoted, session);
            // Reenvio com a mesma chave sai antes de conferir sessão e citação, que podem ter mudado desde o original.
            let repeated = json!({"clientNonce": nonce, "intent": intent});
            if mailbox.is_none()
                && let Some(e) = crate::store::Store::replay_on(&hub.store.db.locked(), bot, &repeated)?
            {
                return Ok(ControlFlow::Break(json!({"entry": e})));
            }
            // Open: recusas que não dependem de resposta em curso saem antes de gravar; com resposta em curso a
            // mensagem entra na fila do Hub (`fork::open_chat_fila`).
            let (lane, effective) = {
                let db = hub.store.db.locked();
                let lane = crate::fork::sessoes::api::send_lane(&db, bot, &b)?;
                let mut effective = row.config.clone();
                if !row.config.is_group() {
                    crate::fork::sessoes::admissao::apply_configured(&db, &lane, &mut effective)?;
                }
                (lane, effective)
            };
            let open_turn = crate::environment::Environment::is_open();
            let open_config = if lane.session.is_some() { &effective } else { &row.config };
            if open_turn {
                crate::fork::open_chat::precheck(hub, open_config, text)?;
            }
            // `replyTo`: the message of this chat it answers (`chat::replies`).
            if hub.groups.blocked(bot) {
                return Err(super::GroupError {
                    code: "group_blocked",
                    message: "O Hub não conseguiu conferir as mensagens pendentes deste grupo. Reinicie o Hub depois de corrigir o problema.",
                }
                .into());
            }
            // A group has no agent of its own to queue behind; its message stays pending until the room's first
            // round has passed it to the members (`fork::grupo_entrega`), so a restart in between can resume it.
            let status = match (row.config.is_group(), open_turn) {
                (true, false) => crate::fork::grupo_entrega::PENDING,
                (true, true) => "sent",
                (false, _) => "queued",
            };
            let mut data = json!({"text": text, "clientNonce": nonce, "status": status, "attachments": attachments, "intent": intent});
            if effect_authority.is_some() && status == "queued" && !open_turn {
                data["remoteAdmissionRequired"] = json!(true);
            }
            crate::computers::registry::remember_source(&hub.store, &b, &mut data);
            // A fila D72 precisa sobreviver até ao crash entre salvar a entrada e entregá-la ao ator.
            if !row.config.is_group()
                && crate::agent::bot::read_waiting_checkpoint(&hub.store, bot)?
                    .as_ref()
                    .is_some_and(crate::agent::bot::checkpoint_waiting_active)
            {
                data["subscriptionQueued"] = json!(true);
            }
            // What the user pasted rather than typed: memory never takes it as the user's own words.
            let pasted: Vec<&str> = b["pasted"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|p| !p.is_empty() && text.contains(p))
                .collect();
            if !pasted.is_empty() {
                data["pasted"] = json!(pasted);
            }
            data["contentOrigin"] = crate::guard_hub::origem::capture(caller, &b, &data);
            // Turno automático do próprio Hub (acordar de tarefa, aviso de comentário): marca Hub-side na origem,
            // depois da captura — nenhum corpo de pedido define nem apaga isso.
            if crate::api::AUTOMATICO.try_get().is_ok() {
                data["contentOrigin"]["hubOrigin"] = json!("automatico");
            }
            if let Some(id) = quoted {
                if open_turn {
                    anyhow::ensure!(
                        hub.store.entry(id).is_some_and(|entry| entry.session_id == lane.session_id()),
                        "unknown message"
                    );
                }
                data["replyTo"] = crate::chat::replies::quote(&hub.store, bot, id)?;
            }
            let antigravity_owner = if crate::agent::backends::is_antigravity(&effective.backend) {
                crate::fork::antigravity::config(&effective)?;
                data[crate::fork::antigravity::ENTRY_MARKER] = json!(true);
                let mut owner = crate::fork::antigravity::owner(hub, caller, &data["contentOrigin"])?;
                if let Some(delivery) = &mailbox {
                    owner = delivery.bind_effect_authority(&owner)?;
                }
                Some(owner)
            } else {
                None
            };
            crate::fork::idioma_app::carimbar(&hub.store, caller, &mut data); // D395
            // MB-1b: a mensagem humana responde, na mesma transação, as perguntas pendentes desta conversa.
            let _ordem = open_turn.then(crate::fork::open_chat_fila::ordem);
            let e = if let (Some(delivery), Some(authority)) = (&mailbox, &mailbox_authority) {
                let Some(new) =
                    crate::fork::owner_question::add_mailbox_message(hub, delivery, authority, &lane, &b, &data)?
                else {
                    return Ok(ControlFlow::Break(json!({})));
                };
                new
            } else if let Some(autoridade) = request_authority {
                let result = crate::fork::owner_question::add_channel_message(hub, autoridade, &lane, &b, &data)?;
                match result {
                    crate::fork::owner_question::Human::New(e) => e,
                    crate::fork::owner_question::Human::Replayed(e) => {
                        return Ok(ControlFlow::Break(json!({"entry": e})));
                    }
                }
            } else {
                match crate::fork::owner_question::add_human_message_no_turno(hub, &lane, &data)? {
                    crate::fork::owner_question::Human::New(e) => e,
                    crate::fork::owner_question::Human::Replayed(e) => {
                        return Ok(ControlFlow::Break(json!({"entry": e})));
                    }
                }
            };
            drop(sweep_fence);
            #[cfg(test)]
            crate::fork::sessoes::call_tests::before_effect(&hub.store, "send_after_commit");
            crate::fork::sessoes::api::title_first_message_authorized(hub, &lane, text, effect_authority);
            // Before the turn starts, so its reply lands unread.
            if let Err(error) = hub.mark_read_authorized(bot, effect_authority) {
                tracing::warn!(%error, bot, "couldn't mark bot read after send");
            }
            if open_turn {
                crate::fork::open_canal::deliver(hub, open_config, lane, &e, effect_authority, text);
            } else if row.config.is_group() {
                // Each member reads it in its room prompt (`chat::group`).
                crate::chat::group::start_authorized(
                    hub,
                    &row.config,
                    lane,
                    crate::fork::grupo_entrega::Delivery::new(&e.id),
                    effect_authority.cloned(),
                )?;
            } else {
                // `/skill …` reaches the agent as "read this skill first"; the chat keeps what was typed.
                let prompt = crate::chat::prompt::of_entry(hub, &row.config, &e.data);
                let result = match hub.login_command_sender(bot) {
                    Ok(sender) => {
                        let enqueue = || {
                            if let Some(owner) = antigravity_owner {
                                hub.antigravity_grants.insert(owner, lane.clone(), &e);
                            }
                            sender
                                .send(Cmd::Send { lane, entry_id: e.id.clone(), text: prompt })
                                .map_err(|_| anyhow!("bot stopped"))
                        };
                        match effect_authority {
                            Some(authority) => {
                                let result = authority.com_saida(hub, None, enqueue);
                                if !caller.is_web_chat()
                                    && result.as_ref().is_err_and(|error| {
                                        !error.is::<crate::fork::autoridade::AutorizacaoEncerrada>()
                                            && !error.is::<crate::fork::autoridade::EpochDaRequisicaoEncerrado>()
                                    })
                                {
                                    let _ = sender.send(Cmd::RestoreUserQueue);
                                }
                                result
                            }
                            None => Ok(enqueue()),
                        }
                    }
                    Err(error) => Ok(Err(error)),
                };
                let result = match result {
                    Ok(result) => result,
                    Err(error)
                        if error.is::<crate::fork::autoridade::AutorizacaoEncerrada>()
                            || error.is::<crate::fork::autoridade::EpochDaRequisicaoEncerrado>() =>
                    {
                        Err(error)
                    }
                    Err(error) => {
                        tracing::warn!(%error, "remote send admission check unavailable");
                        if !caller.is_web_chat() {
                            return Err(error);
                        }
                        Err(error)
                    }
                };
                if let Err(error) = result {
                    if caller.is_web_chat() {
                        let e = hub.fail_web_turn(&e).unwrap_or(e);
                        return Ok(ControlFlow::Break(json!({"entry": e})));
                    }
                    if effect_authority.is_some() {
                        hub.fail_remote_turn(&e.id, "queued");
                    }
                    if effect_authority.is_some() && mailbox.is_some() {
                        return Ok(ControlFlow::Break(json!({"entry": e})));
                    }
                    return Err(error);
                }
            }
            json!({"entry": e})
        }
        // A finished voice call, as a line in the chat ("Voice chat · 0:16").
        "logCall" => {
            let bot = str_arg(&b, "botId")?;
            hub.store.bot(bot)?.filter(|r| !r.deleted).ok_or_else(|| anyhow!("unknown bot"))?;
            let seconds = b["seconds"].as_u64().unwrap_or(0);
            let data = json!({"text": "Voice chat", "callSeconds": seconds});
            let e = hub.add_entry(&Lane::main(bot), EntryKind::Notice, hub.store.max_turn(bot), &data);
            json!({"entry": e})
        }
        "retrySubscription" => {
            let bot = str_arg(&b, "botId")?;
            let entry_id = str_arg(&b, "entryId")?.to_owned();
            hub.send_cmd(bot, Cmd::RetrySubscription { entry_id })?;
            json!({})
        }
        "stop" => {
            let bot = str_arg(&b, "botId")?;
            if let Some(lane) = crate::fork::gaveta::seletor(&b)? {
                crate::fork::gaveta::parar(
                    hub,
                    caller,
                    b["spaceId"].as_str().unwrap_or(crate::fork::spaces::PERSONAL),
                    bot,
                    &lane,
                    crate::fork::gaveta::visto(&b)?,
                )
                .await?;
                return Ok(ControlFlow::Break(json!({})));
            }
            match hub.store.bot(bot)? {
                Some(row) if crate::environment::Environment::is_open() && row.config.is_group() => {
                    let sala = Lane::main(bot);
                    for member in &row.config.members {
                        crate::fork::open_chat::stop_lane(member, &sala)?;
                    }
                }
                _ if crate::environment::Environment::is_open() => crate::fork::open_chat::stop(bot)?,
                Some(row) if row.config.is_group() => {
                    // Gravada antes da confirmação: a mensagem parada nunca é retomada no boot.
                    crate::fork::grupo_entrega::stop(hub, bot)?;
                }
                _ => {
                    crate::fork::spaces::legacy_control(
                        hub,
                        b["spaceId"].as_str().unwrap_or(crate::fork::spaces::PERSONAL),
                        bot,
                        false,
                    )
                    .await?;
                }
            }
            json!({})
        }
        // Liberação explícita do dono depois de um reinício com efeito incerto. Não repete o turno interrompido:
        // só devolve à admissão o que ficou na fila desta conversa.
        "releaseConversation" => {
            anyhow::ensure!(
                matches!(caller, Caller::Local),
                "local_only: só este computador libera a conversa pausada."
            );
            let chat = str_arg(&b, "botId")?;
            json!({"released": crate::fork::bot_admission::release_conversation(&hub.store, chat)?})
        }
        // DON-907 (D431): ações por mensagem na fila; autoridade ORIGINAL capturada na entrada (`agent::bot::fork_fila`).
        "queuedRemove" | "queuedEdit" | "queuedMove" | "queuedSendNow" => {
            crate::agent::bot::queued_rpc(hub, caller, method, &b).await?
        }
        "newSession" => {
            // Sessões PR5: autoridade ORIGINAL capturada aqui, antes de qualquer espera, e levada até a Tx do ator.
            let autoridade = crate::fork::autoridade::Autoridade::capturar(hub, caller)?;
            crate::fork::spaces::legacy_restart(
                hub,
                b["spaceId"].as_str().unwrap_or(crate::fork::spaces::PERSONAL),
                str_arg(&b, "botId")?,
                autoridade,
            )
            .await?;
            json!({})
        }
        "memory" | "saveMemory" | "pinMemory" | "archiveMemory" | "forgetMemory" | "clearMemory" | "undoDream"
        | "answerMemory" | "undoMemory" | "memoryFile" | "saveMemoryFile" | "deleteMemoryFile"
        | "restoreMemoryFile" => crate::chat::memory::call(hub, method, &b).await?,
        "editHandoff" | "keepConversation" => crate::chat::handoff::call(hub, method, &b)?,
        "react" => {
            let e = hub.react(str_arg(&b, "entryId")?, str_arg(&b, "emoji")?)?;
            json!({"entry": e})
        }
        "respondPermission" => {
            if let Some(entry) = b["entryId"].as_str().and_then(|id| hub.store.entry(id))
                && entry.data["ownerDeviceOnly"] == true
            {
                crate::fork::antigravity::authenticated_owner(hub, caller)?;
            }
            crate::fork::permission_card::respond(hub, &b).await?
        }
        _ => return Ok(ControlFlow::Continue(b)),
    };
    if read_result {
        crate::fork::sessoes::bindings::recheck_optional(hub, execution)?;
    }
    Ok(ControlFlow::Break(result))
}
