use crate::{Cli, Sub, api::devices::Caller, environment::Environment};
use anyhow::Result;
use clap::{Parser, Subcommand};
use serde_json::Value;

pub(crate) const SOCKET_PEER: std::net::SocketAddr =
    std::net::SocketAddr::V4(std::net::SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 0));

#[derive(Parser)]
#[command(name = "mexerica-open-hub", version)]
struct OpenCli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Serve {
        #[arg(long)]
        port: u16,
        #[arg(long)]
        bind: String,
        #[arg(long)]
        only_this_mac: bool,
    },
}

pub(crate) fn cli() -> Cli {
    let Command::Serve { port, bind, only_this_mac } = OpenCli::parse().command;
    Cli { cmd: Some(Sub::Serve { port, bind: Some(bind), only_this_mac, web_dir: None, desktop_socket: false }) }
}

pub(crate) fn require_executor() -> std::io::Result<()> {
    if Environment::is_open() {
        return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Mexerica Open has no isolated executor"));
    }
    Ok(())
}

pub(crate) fn check_request(caller: &Caller, method: &str, body: &Value) -> Result<()> {
    if !Environment::is_open() || open_allows(caller, method, body) {
        return Ok(());
    }
    Err(recusa(method))
}

/// A conferência de conta precisa do executor isolado que a Open não tem: o código estável deixa o app distinguir essa
/// recusa de uma permissão negada num Hub completo.
fn recusa(method: &str) -> anyhow::Error {
    if method == "connectorVerify" {
        return anyhow::anyhow!("open_executor_unavailable: a Open não tem o executor isolado que confere a conta.");
    }
    crate::api::devices::Forbidden.into()
}

/// Métodos das páginas de Ajustes religadas na Open (memória, Nunca fazer, Instruções, Delegação, Bot de fundo,
/// Atividade, Armazenamento, Uso, Computadores e dispositivos e Lugares de trabalho), todos só do dono local.
const SETTINGS_LOCAL: [&str; 31] = [
    "restoreFunctionModel",
    "restoreFunctionModels",
    "donnaUsageLimits",
    "donnaUsageLimitsSave",
    "donnaCeiling",
    "donnaCeilingSave",
    "donnaCeilingRelease",
    "donnaUsageHistory",
    "donnaEngineAccountUsage",
    "devices",
    "pairing",
    "revokeDevice",
    "setApproval",
    "accessRequests",
    "decideAccessRequest",
    "memoryProfile",
    "saveMemoryProfile",
    "memoryLearning",
    "saveMemoryLearning",
    "instrucaoGeral",
    "instrucaoGeralSalvar",
    "donnaDelegationRules",
    "donnaDelegationRulesSave",
    "functionModels",
    "checkFunctionModel",
    "saveFunctionModel",
    "backgroundSpaceSelections",
    "saveBackgroundSpaceSelection",
    "backgroundHistory",
    "donnaStorageReport",
    "donnaCostReport",
];

/// Plugins (`WhatsApp` e Gerente de e-mail), também só do dono local.
const WHATSAPP_LOCAL: [&str; 22] = [
    "donnaMailManager",
    "donnaMailManagerSave",
    "donnaMailManagerConnect",
    "donnaMailManagerDisconnect",
    "donnaMailManagerGrant",
    "donnaWhatsapp",
    "donnaWhatsappSave",
    "donnaWhatsappBotSave",
    "donnaWhatsappChats",
    "donnaWhatsappMessages",
    "donnaWhatsappQueue",
    "donnaWhatsappQueueDecide",
    "donnaWhatsappMarkRead",
    "donnaWhatsappChatMark",
    "donnaWhatsappChatErase",
    "donnaWhatsappGroupAuto",
    "donnaWhatsappSend",
    "donnaWhatsappSendDraft",
    "donnaWhatsappPair",
    "donnaWhatsappPairCancel",
    "donnaWhatsappDisconnect",
    "donnaWhatsappWacliRetry",
];

/// Lista fechada do que a Open aceita: todo método fora dela, inclusive os de conexões de IA, é recusado.
pub(crate) fn open_allows(caller: &Caller, method: &str, body: &Value) -> bool {
    match method {
        "respondPermission" => matches!(caller, Caller::Local) && crate::fork::open_tool_actions::app_response(body),
        "history" => {
            matches!(caller, Caller::Local)
                || body["sessionId"].is_null()
                || body["sessionId"].as_str().is_some_and(|id| body["botId"] == id)
        }
        "sessions" => matches!(caller, Caller::Local) || caller.is_web_chat(),
        "botGroups" => caller.is_web_chat(),
        // Skills: só o dono local, e instalar só do catálogo embutido (sem source, sem texto escrito à mão).
        "installSkill" => {
            matches!(caller, Caller::Local)
                && body.get("catalogId").is_some_and(Value::is_string)
                && body.get("source").is_none()
                && body.get("name").is_none()
        }
        // Conectores: só o dono local; o segredo entra no cofre do Hub e nunca volta. MCP por comando (processo local) não existe na Open.
        "marketPersonalizado" | "installConnector" => {
            matches!(caller, Caller::Local) && body.get("command").is_none_or(Value::is_null)
        }
        "marketServico"
        | "marketContas"
        | "marketConectar"
        | "marketContaRenomear"
        | "marketContaDesconectar"
        | "marketGoogleApp"
        | "marketGoogleAppSalvar"
        | "marketGoogleAppRemover"
        | "marketAppProprioSalvar"
        | "marketAppProprioRemover"
        | "marketMicrosoftLogin"
        | "connectors"
        | "connectorSignIn"
        | "connectorSignInFinish"
        | "credentialUpdateConnector"
        | "removeConnector"
        | "marketBotContas"
        | "marketBotContasDefinir"
        | "marketFerramentas"
        | "marketFerramentaLigar"
        | "marketFerramentaDesligar"
        | "marketPropostaAprovar"
        | "marketPropostaRecusar"
        | "marketPropostaEntrar"
        | "marketPropostaConfirmarLogin"
        | "credentialStatus"
        | "credentialLogins"
        | "credentialSaveLogin"
        | "credentialLabelLogin"
        | "credentialRemoveLogin"
        | "sessionCreate"
        | "donnaTaskProposals"
        | "undoAccessGrant"
        | "donnaTimes"
        | crate::fork::pedidos_time::METHOD
        | crate::fork::browser::METHOD
        | crate::fork::browser::local::STATE
        | crate::fork::browser::local::CONSENT
        | crate::fork::browser::local::FRAME
        | crate::fork::native_catalog::METHOD
        | "skills"
        | "marketSkills"
        | "skillDetails"
        | "removeSkill"
        | "donnaSpaceBirth"
        | "routines"
        | "routinesOverview"
        | "routineSchedule"
        | "routinesPause"
        | "saveRoutine"
        | "setRoutineEnabled"
        | "deleteRoutine"
        | "setRoutinesPaused"
        | "runRoutine"
        // Manuais e notas do bot (aba Memória): só o dono local; o texto escrito entra nas instruções do turno.
        | "memory"
        | "memoryFile"
        | "saveMemoryFile"
        | "deleteMemoryFile"
        | "restoreMemoryFile"
        | "saveMemory"
        | "pinMemory"
        | "archiveMemory"
        | "forgetMemory"
        | "clearMemory"
        | "nuncaFazer"
        | "nuncaFazerAdicionar"
        | "nuncaFazerEditar"
        | "nuncaFazerRemover"
        | "nuncaFazerReordenar" => matches!(caller, Caller::Local),
        // Ajustes completos e Plugins (WhatsApp): só o dono local, sem conta Mexerica, chave, SSH nem tela.
        m if SETTINGS_LOCAL.contains(&m)
            || WHATSAPP_LOCAL.contains(&m)
            || crate::fork::onde_roda::tipos::METHODS.contains(&m) =>
        {
            matches!(caller, Caller::Local)
        }


        crate::fork::native_catalog::ADD_METHOD => {
            // Fora do Pessoal, só com a conta de IA escolhida; o Hub a confere como na criação manual.
            matches!(caller, Caller::Local)
                && match body["spaceId"].as_str() {
                    Some(crate::fork::spaces::PERSONAL) => true,
                    Some(_) => body["engineAccountId"].as_str().is_some_and(|id| !id.trim().is_empty()),
                    None => false,
                }
        }
        "hello"
        | crate::fork::workspace::METHOD
        | "refreshBackends"
        | "teamSettings"
        | "usage"
        | "markRead"
        | "donnaSpaces"
        | "donnaSpaceCreate"
        | "donnaSpaceUpdate"
        | "donnaSpaceReorder"
        | "donnaOwnerPresentation"
        | "donnaEngineAccounts"
        | "donnaEngineAccess"
        | "donnaOnboardingStatus"
        | "donnaOnboardingDetect"
        | "marketCatalogo"
        | crate::fork::open_modelo::SET_METHOD
        | "donnaBotEditor"
        | "donnaBotEditorSave"
        | "donnaConversations"
        | "donnaConversationHistory"
        | "donnaConversationRead"
        | "donnaContext"
        | "stop"
        | "deleteBot"
        | "reorderBots" => true,
        // Compactar gasta a conta do motor e muda a thread: só o dono deste computador.
        "donnaContextCompact" => matches!(caller, Caller::Local),
        // Limpar apaga a conversa: só o dono deste computador, com a confirmação do app no corpo.
        crate::fork::open_contexto::CLEAR_METHOD => {
            matches!(caller, Caller::Local) && body.get("confirm").and_then(Value::as_bool) == Some(true)
        }
        "createBot" | "updateBot" => {
            body.get("cwd").is_none_or(|cwd| cwd.as_str() == Some(""))
                && (matches!(caller, Caller::Local)
                    || ["skills", "skillSelection", crate::fork::open_command_settings::FIELD]
                        .iter().all(|key| body.get(key).is_none()))
        }
        "upload" | "unlockUpload" => matches!(caller, Caller::Local),
        // Sessão extra só do dono local e sem anexos; o Hub confere bot e estado.
        "send" => {
            let no_attachments = body.get("attachments").is_none_or(|a| a.is_null() || a.as_array().is_some_and(Vec::is_empty));
            let local = matches!(caller, Caller::Local);
            match body.get("sessionId") {
                None | Some(Value::Null) => local || no_attachments,
                Some(Value::String(id)) => (local || body["botId"] == id.as_str()) && no_attachments,
                Some(_) => false,
            }
        }
        _ if crate::fork::projetos::LOCAL_MANUAL_METHODS.contains(&method) => matches!(caller, Caller::Local),
        _ if crate::fork::composio_propria::METHODS.contains(&method) => matches!(caller, Caller::Local),
        _ if crate::fork::engine_setup::open_login_method(method) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{open_allows, recusa};
    use crate::{
        api::devices::{Caller, Forbidden},
        store::Scope,
    };
    use serde_json::json;

    #[test]
    fn a_conferencia_de_conta_recusa_com_codigo_proprio_e_o_resto_segue_403() {
        assert!(recusa("connectorVerify").to_string().starts_with("open_executor_unavailable:"));
        assert!(recusa("connectorCall").is::<Forbidden>());
        let (status, message) = crate::api::error_status(&recusa("connectorVerify"));
        assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
        assert!(message.starts_with("open_executor_unavailable:"));
    }

    #[test]
    fn open_libera_criar_space_com_principal_so_ao_dono_local() {
        let device = Caller::Device { key: "device".into(), scopes: vec![Scope::Control], autoridade: None };
        let body = json!({"name": "Space", "principal": {"backend": "codex", "engineAccountId": "conta"}});
        assert!(open_allows(&Caller::Local, "donnaSpaceBirth", &body));
        assert!(!open_allows(&device, "donnaSpaceBirth", &body));
    }

    #[test]
    fn open_projetos_manuais_so_para_o_dono_local() {
        let device = Caller::Device { key: "device".into(), scopes: vec![Scope::Control], autoridade: None };
        let pairing = Caller::Pairing { key: "pairing".into() };
        for method in crate::fork::projetos::LOCAL_MANUAL_METHODS {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method}");
            assert!(!open_allows(&device, method, &json!({})), "{method}");
            assert!(!open_allows(&pairing, method, &json!({})), "{method}");
        }
        for method in [
            "donnaTaskStart",
            "donnaTaskSchedule",
            "donnaTaskAgenda",
            "donnaTaskSessions",
            "donnaTaskComment",
            "donnaTaskComments",
            "donnaTaskProposalDecide",
        ] {
            assert!(!open_allows(&Caller::Local, method, &json!({})), "{method}");
        }
    }

    #[test]
    fn open_libera_propostas_equipes_e_biblioteca_so_ao_dono_local() {
        let device = Caller::Device { key: "device".into(), scopes: vec![Scope::Control], autoridade: None };
        for method in ["donnaTaskProposals", "donnaTimes", "donnaNativeCatalog", "donnaTeamRequests"] {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method}");
            assert!(!open_allows(&device, method, &json!({})), "{method}");
        }
        let personal = json!({"spaceId": crate::fork::spaces::PERSONAL});
        assert!(open_allows(&Caller::Local, "donnaNativeCatalogAdd", &personal));
        assert!(!open_allows(&device, "donnaNativeCatalogAdd", &personal));
        let space = json!({"spaceId": "outro-space", "engineAccountId": "conta"});
        assert!(open_allows(&Caller::Local, "donnaNativeCatalogAdd", &space));
        assert!(!open_allows(&device, "donnaNativeCatalogAdd", &space));
        for body in [
            json!({}),
            json!({"spaceId": "outro-space"}),
            json!({"spaceId": "outro-space", "engineAccountId": " "}),
            json!({"spaceId": "outro-space", "engineAccountId": null}),
        ] {
            assert!(!open_allows(&Caller::Local, "donnaNativeCatalogAdd", &body));
        }
        for method in [
            "donnaTaskProposalDecide",
            "donnaTimesPreview",
            "donnaTimesSave",
            "installSkill",
            "readUpload",
            "unknownMethod",
        ] {
            assert!(!open_allows(&Caller::Local, method, &json!({})), "{method}");
        }
    }

    #[test]
    fn open_religa_ajustes_e_whatsapp_so_ao_dono_local() {
        let device = Caller::Device { key: "device".into(), scopes: vec![Scope::Control], autoridade: None };
        let religados = super::SETTINGS_LOCAL.iter().chain(super::WHATSAPP_LOCAL.iter());
        for method in religados {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method} é do dono local");
            assert!(!open_allows(&device, method, &json!({})), "{method} não é de aparelho");
            let pairing = Caller::Pairing { key: "pareando".into() };
            assert!(!open_allows(&pairing, method, &json!({})), "{method} não é de pareamento");
        }
        for method in crate::fork::onde_roda::tipos::METHODS {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method} é do dono local");
            assert!(!open_allows(&device, method, &json!({})), "{method} não é de aparelho");
        }
        for method in [
            "donnaWorkplaceInexistente",
            "setVoiceKey",
            "voiceSession",
            "voiceTranscribe",
            "setScreenEnabled",
            "donnaScreenAccess",
            "installHostUpdate",
            "donnaWhatsappUnknown",
        ] {
            assert!(!open_allows(&Caller::Local, method, &json!({})), "{method} continua fechado");
        }
    }

    #[test]
    fn open_deixa_so_o_dono_local_usar_a_chave_propria_do_composio() {
        let device = Caller::Device { key: "aparelho".into(), scopes: vec![Scope::Control], autoridade: None };
        for method in crate::fork::composio_propria::METHODS {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method} é livre para o dono local");
            assert!(!open_allows(&device, method, &json!({})), "{method} não abre para aparelho");
        }
    }

    #[test]
    fn open_recusa_os_metodos_de_planos_de_codigo_e_de_chaves() {
        for method in crate::fork::planos_codigo::METHODS.into_iter().chain([
            "engineGoKeySave",
            "setAgentEnv",
            "agentAuthenticate",
        ]) {
            assert!(!open_allows(&Caller::Local, method, &json!({})), "{method} não pode existir na Open");
        }
        assert!(open_allows(&Caller::Local, "hello", &json!({})));
        assert!(open_allows(&Caller::Local, "donnaOnboardingStatus", &json!({})));
        assert!(open_allows(&Caller::Local, "donnaOnboardingDetect", &json!({})));
        assert!(open_allows(&Caller::Local, "marketCatalogo", &json!({})));
        for method in ["connectorCall", "connectorTarget"] {
            assert!(!open_allows(&Caller::Local, method, &json!({})));
        }
        assert!(!open_allows(&Caller::Local, "donnaOnboardingSave", &json!({})));
        assert!(open_allows(&Caller::Local, "createBot", &json!({})));
        assert!(!open_allows(&Caller::Local, "createBot", &json!({"cwd": "/tmp"})));
        assert!(open_allows(&Caller::Local, "send", &json!({"text": "oi"})));
        assert!(open_allows(&Caller::Local, "send", &json!({"attachments": null, "sessionId": null})));
        assert!(open_allows(&Caller::Local, "send", &json!({"attachments": ["arquivo"]})));
        assert!(open_allows(&Caller::Local, "upload", &json!({})));
        assert!(open_allows(&Caller::Local, "send", &json!({"sessionId": "extra", "text": "oi"})));
        assert!(!open_allows(&Caller::Local, "send", &json!({"sessionId": ["extra"]})));
        assert!(!open_allows(&Caller::Local, "send", &json!({"sessionId": "extra", "attachments": ["arquivo"]})));
        let device = Caller::Device { key: "aparelho".into(), scopes: vec![Scope::Control], autoridade: None };
        let web = Caller::Device { key: "web-ficticia".into(), scopes: vec![Scope::WebChat], autoridade: None };
        assert!(open_allows(&web, "botGroups", &json!({})));
        assert!(!open_allows(&web, "botGroupsEdit", &json!({})));
        assert!(!open_allows(&device, "botGroups", &json!({})));
        assert!(open_allows(&device, "send", &json!({"text": "oi"})));
        assert!(!open_allows(&device, "send", &json!({"sessionId": "extra"})));
        assert!(!open_allows(&device, "history", &json!({"sessionId": "extra"})));
        assert!(!open_allows(&device, "send", &json!({"attachments": ["arquivo"]})));
        assert!(open_allows(&device, "send", &json!({"attachments": []})));
        assert!(!open_allows(&device, "upload", &json!({})));
        for method in ["sessions", "sessionCreate"] {
            assert!(open_allows(&Caller::Local, method, &json!({"botId": "b"})), "{method}");
            assert!(!open_allows(&device, method, &json!({"botId": "b"})), "{method}");
        }
        for method in [
            "sessionClose",
            "sessionContinue",
            "sessionRename",
            "sessionEngineSet",
            "sessionDelete",
            "sessionAutoCloseConfig",
        ] {
            assert!(!open_allows(&Caller::Local, method, &json!({"botId": "b"})), "{method} continua fechado na Open");
        }
    }

    const ROTINAS: [&str; 9] = [
        "routines",
        "routinesOverview",
        "routineSchedule",
        "routinesPause",
        "saveRoutine",
        "setRoutineEnabled",
        "deleteRoutine",
        "setRoutinesPaused",
        "runRoutine",
    ];

    #[test]
    fn open_so_deixa_o_dono_local_ler_e_gravar_nunca_fazer() {
        let device = Caller::Device { key: "aparelho".into(), scopes: vec![Scope::Control], autoridade: None };
        for method in
            ["nuncaFazer", "nuncaFazerAdicionar", "nuncaFazerEditar", "nuncaFazerRemover", "nuncaFazerReordenar"]
        {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method} é do dono local");
            assert!(!open_allows(&device, method, &json!({})), "{method} não é de aparelho");
        }
    }

    #[test]
    fn open_so_deixa_o_dono_local_ler_e_escrever_manuais_do_bot() {
        let device = Caller::Device { key: "aparelho".into(), scopes: vec![Scope::Control], autoridade: None };
        for method in [
            "memory",
            "memoryFile",
            "saveMemoryFile",
            "deleteMemoryFile",
            "restoreMemoryFile",
            "saveMemory",
            "pinMemory",
            "archiveMemory",
            "forgetMemory",
            "clearMemory",
        ] {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method} é do dono local");
            assert!(!open_allows(&device, method, &json!({})), "{method} não é de aparelho");
        }
        for method in ["undoDream", "answerMemory", "undoMemory", "releaseMemoryRefusal", "approveMemorySuggestion"] {
            assert!(!open_allows(&Caller::Local, method, &json!({})), "{method} continua fechado");
        }
    }

    #[test]
    fn open_so_deixa_este_computador_gerir_rotinas() {
        let device = Caller::Device { key: "aparelho".into(), scopes: vec![Scope::Control], autoridade: None };
        for method in ROTINAS {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method} é do computador");
            assert!(!open_allows(&device, method, &json!({})), "{method} não é de aparelho");
        }
        for method in ["routineWebhook", "routineCall", "duplicateRoutine"] {
            assert!(!open_allows(&Caller::Local, method, &json!({})), "{method} não existe na Open");
        }
    }

    #[test]
    fn open_skills_so_para_o_dono_local_e_so_do_catalogo() {
        let device = Caller::Device { key: "device".into(), scopes: vec![Scope::Control], autoridade: None };
        for method in ["skills", "marketSkills", "skillDetails", "removeSkill"] {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method}");
            assert!(!open_allows(&device, method, &json!({})), "{method} fora do dono local");
        }
        let catalogo = json!({"catalogId": "grilling", "expectedDigest": "vista"});
        assert!(open_allows(&Caller::Local, "installSkill", &catalogo));
        assert!(!open_allows(&device, "installSkill", &catalogo));
        for body in [
            json!({}),
            json!({"source": "pdf"}),
            json!({"name": "manual", "description": "d", "instructions": "texto"}),
            json!({"catalogId": "grilling", "source": "pdf"}),
            json!({"catalogId": 7}),
        ] {
            assert!(!open_allows(&Caller::Local, "installSkill", &body), "{body}");
        }
        let selecao = json!({"id": "b", "skillSelection": {"protocol": 1, "skillId": "grilling", "enabled": true}});
        assert!(open_allows(&Caller::Local, "updateBot", &selecao));
        assert!(!open_allows(&device, "updateBot", &selecao), "ligar skill fora do dono local");
        assert!(!open_allows(&device, "createBot", &json!({"name": "n", "skills": ["grilling"]})));
        assert!(open_allows(&device, "updateBot", &json!({"id": "b", "name": "n"})));
        for method in ["extensaoEmTodosAplicar", "extensaoNovosBotsDefinir"] {
            assert!(!open_allows(&Caller::Local, method, &json!({})), "{method} continua fechado");
        }
    }

    const CONECTORES: [&str; 26] = [
        "marketPersonalizado",
        "marketServico",
        "marketContas",
        "marketConectar",
        "marketContaRenomear",
        "marketContaDesconectar",
        "marketGoogleApp",
        "marketGoogleAppSalvar",
        "marketGoogleAppRemover",
        "marketAppProprioSalvar",
        "marketAppProprioRemover",
        "marketMicrosoftLogin",
        "connectors",
        "connectorSignIn",
        "connectorSignInFinish",
        "credentialUpdateConnector",
        "installConnector",
        "marketBotContas",
        "marketBotContasDefinir",
        "marketFerramentas",
        "marketFerramentaLigar",
        "marketFerramentaDesligar",
        "credentialStatus",
        "credentialLogins",
        "credentialSaveLogin",
        "credentialLabelLogin",
    ];

    #[test]
    fn open_so_deixa_o_dono_local_conectar_servicos() {
        let device = Caller::Device { key: "aparelho".into(), scopes: vec![Scope::Control], autoridade: None };
        for method in CONECTORES.into_iter().chain(["removeConnector", "credentialRemoveLogin"]) {
            assert!(open_allows(&Caller::Local, method, &json!({})), "{method} é do dono local");
            assert!(!open_allows(&device, method, &json!({})), "{method} não é de aparelho");
        }
        assert!(open_allows(
            &Caller::Local,
            "marketPersonalizado",
            &json!({"name": "n", "url": "https://x.example.invalid", "command": null})
        ));
        for method in ["marketPersonalizado", "installConnector"] {
            for body in [json!({"command": "npx servidor"}), json!({"command": ""})] {
                assert!(!open_allows(&Caller::Local, method, &body), "{method} por comando é shell: {body}");
            }
        }
        for method in
            ["importConnectors", "connectorTarget", "connectorCall", "connectorVerify", "credentialSetOnePassword"]
        {
            assert!(!open_allows(&Caller::Local, method, &json!({})), "{method} continua fechado");
        }
    }
}

#[cfg(unix)]
pub(crate) use unix::serve;

#[cfg(unix)]
mod unix {
    use super::{Environment, Result, SOCKET_PEER};
    use crate::fork::desktop_socket::{SocketFile, watch_stdin};
    use crate::fork::private_fs::{self, Directory};
    use crate::hub::Hub;
    use crate::service::mac_local::LOOPBACK;
    use anyhow::{Context, ensure};
    use axum::{Extension, extract::ConnectInfo};
    use std::fs;
    use std::future::IntoFuture;
    use std::io;
    use std::net::Ipv4Addr;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use tokio::net::TcpListener;

    const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
    const MARKER: &str = ".open-profile-v1";
    const PROFILE_FORMAT: &[u8] = b"mexerica-open-v1\n";

    struct Profile {
        data: PathBuf,
        socket: PathBuf,
    }

    impl Profile {
        fn from_environment() -> Result<Self> {
            for name in ["MEXERICA_HOME", "DONNABOT_HOME", "CODYNC_HOME"] {
                ensure!(std::env::var_os(name).is_none(), "Mexerica Open does not accept data overrides");
            }
            ensure!(std::env::var_os("PATH").is_some_and(|path| path == SYSTEM_PATH), "invalid Mexerica Open PATH");
            let path = |key| std::env::var_os(key).map(PathBuf::from).with_context(|| format!("{key} is required"));
            let home = path("HOME")?;
            let tmp = path("TMPDIR")?;
            let socket = path("OPEN_HUB_SOCKET")?;
            let cwd = std::env::current_dir()?;
            Self::validate(&home, &tmp, &socket, &cwd)
        }

        fn validate(home: &Path, tmp: &Path, socket: &Path, cwd: &Path) -> Result<Self> {
            let root = home.parent().context("missing Mexerica Open profile")?;
            ensure!(
                root.file_name().is_some_and(|name| name == Environment::Open.data_folder())
                    && home == root.join("home")
                    && cwd == home
                    && tmp == root.join("tmp"),
                "invalid Mexerica Open profile layout"
            );
            let session = session_directory(socket, tmp)?;
            for dir in [root, home, tmp, session] {
                private_directory(dir)?;
            }
            match fs::symlink_metadata(socket) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => (),
                Err(error) => return Err(error.into()),
                Ok(_) => anyhow::bail!("Mexerica Open socket already exists"),
            }
            Ok(Self { data: home.join(Environment::Open.data_folder()), socket: socket.to_path_buf() })
        }

        fn reserve_data(&self) -> Result<fs::File> {
            match fs::symlink_metadata(&self.data) {
                Ok(_) => private_directory(&self.data)?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    Directory::open(&self.data, true)?;
                }
                Err(error) => return Err(error.into()),
            }
            validate_data(&self.data)?;
            let lock = crate::service::lock_host_at(&self.data.join("host.lock"))?;
            let marker = self.data.join(MARKER);
            if let Some(contents) = private_fs::read(&marker)? {
                ensure!(contents == PROFILE_FORMAT, "invalid Mexerica Open data marker");
            } else {
                for entry in fs::read_dir(&self.data)? {
                    ensure!(entry?.file_name() == "host.lock", "refusing data from another Mexerica installation");
                }
                private_fs::create_atomic(&marker, PROFILE_FORMAT)?;
            }
            Ok(lock)
        }

        fn open_store(&self) -> Result<crate::store::Store> {
            use crate::store::{Store, personal_database};
            let path = self.data.join("codync.db");
            if let Some(database) = personal_database::capture(&path)? {
                ensure!(!database.evidence().personal, "personal database unavailable in Mexerica Open");
                return Store::open_personal(database);
            }
            Store::open_created(personal_database::create_exclusive(&path)?)
        }
    }

    fn session_directory<'a>(socket: &'a Path, tmp: &Path) -> Result<&'a Path> {
        let session = socket.parent().context("missing Mexerica Open session directory")?;
        ensure!(
            socket.as_os_str() == session.join("s").as_os_str()
                && socket.as_os_str().as_bytes().len() <= 103
                && session.parent() == Some(tmp)
                && session.file_name().is_some_and(|name| name.as_bytes().starts_with(b"h-")),
            "invalid Mexerica Open socket layout"
        );
        Ok(session)
    }

    fn private_directory(path: &Path) -> Result<()> {
        ensure!(path.is_absolute(), "relative Mexerica Open directory");
        let metadata = Directory::open(path, false)?.0.metadata()?;
        ensure!(path.canonicalize()?.as_os_str() == path, "noncanonical Mexerica Open directory");
        ensure!(metadata.mode() & 0o7777 == 0o700, "Mexerica Open directories require mode 0700");
        Ok(())
    }

    /// Pasta de ajudantes que o Codex recria a cada início em `.codex/tmp`; fica com links quando ele é morto à força.
    fn codex_helpers(path: &Path) -> bool {
        fn name(path: Option<&Path>) -> &str {
            path.and_then(Path::file_name).and_then(|name| name.to_str()).unwrap_or_default()
        }
        let folder = name(Some(path));
        (folder == "arg0" || folder.strip_prefix("arg0-").is_some_and(|os| os.bytes().all(|b| b.is_ascii_lowercase())))
            && name(path.parent()) == "tmp"
            && name(path.parent().and_then(Path::parent)) == ".codex"
    }

    fn validate_data(root: &Path) -> Result<()> {
        let mut pending = vec![root.to_path_buf()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                let metadata = entry.metadata()?;
                ensure!(metadata.uid() == private_fs::uid(), "wrong owner in Mexerica Open data");
                if kind.is_dir() && codex_helpers(&entry.path()) {
                    // O Codex recria a pasta a cada início e a limpa sozinha; deixada com links por um encerramento
                    // forçado, ela é inofensiva e a abertura só a tolera, sem apagar nada.
                } else if kind.is_dir() {
                    ensure!(metadata.mode() & 0o022 == 0, "writable directory in Mexerica Open data");
                    pending.push(entry.path());
                } else {
                    ensure!(
                        kind.is_file() && metadata.nlink() == 1 && metadata.mode() & 0o022 == 0,
                        "unsafe file in Mexerica Open data"
                    );
                }
            }
        }
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn startup_tolerates_codex_helper_links_and_still_refuses_any_other_link() {
        use std::os::unix::fs::{DirBuilderExt, symlink};
        let root = std::env::temp_dir().join(format!("open-data-{}", uuid::Uuid::new_v4()));
        let tmp = root.join("engine-setup/accounts/a1/h1/.codex/tmp");
        let helpers = tmp.join("arg0-macos/codex-sessao");
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&helpers).unwrap();
        symlink("/usr/bin/true", helpers.join("apply_patch")).unwrap();
        validate_data(&root).unwrap();
        assert!(helpers.join("apply_patch").exists(), "a abertura só tolera a pasta de ajudantes e não apaga nada");
        symlink("/usr/bin/true", tmp.join("apply_patch")).unwrap();
        assert!(validate_data(&root).is_err(), "link fora da pasta de ajudantes continua recusado");
        let _ = fs::remove_dir_all(&root);
    }

    pub(crate) async fn serve(port: u16, bind: Option<&str>, only_this_mac: bool) -> Result<()> {
        ensure!(
            only_this_mac && bind == Some(LOOPBACK) && port == Environment::Open.port(),
            "Mexerica Open requires its fixed loopback configuration"
        );
        let mut eof = watch_stdin()?;
        let profile = Profile::from_environment()?;
        // SAFETY: processo Open próprio, antes de criar qualquer arquivo ou filho.
        unsafe { libc::umask(0o077) };
        let mut stop = std::pin::pin!(async {
            tokio::select! {
                _ = &mut eof => (),
                () = crate::shutdown_signal() => (),
            }
        });
        let tcp = tokio::select! {
            biased;
            () = &mut stop => return Ok(()),
            result = TcpListener::bind((Ipv4Addr::LOCALHOST, port)) => result.context("binding the dedicated Mexerica Open port")?,
        };
        let (unix, socket_file) = SocketFile::bind(profile.socket.clone())?;
        let _lock = profile.reserve_data()?;
        crate::configure_logging();
        let hub = tokio::select! {
            biased;
            () = &mut stop => return Ok(()),
            result = initialize(&profile, port) => result?,
        };
        let socket_router = crate::api::desktop_socket_router(hub.clone()).layer(Extension(ConnectInfo(SOCKET_PEER)));
        let result = tokio::select! {
            biased;
            () = &mut stop => Ok(()),
            result = axum::serve(unix, socket_router).into_future() => result,
            result = axum::serve(tcp, axum::Router::new()).into_future() => result,
        };
        crate::fork::engine_setup::shutdown_open(&hub).await;
        crate::fork::open_chat::shutdown(&hub).await;
        hub.shutdown().await;
        crate::agent::acp::stopped().await;
        drop(socket_file);
        result?;
        std::process::exit(0)
    }

    async fn initialize(profile: &Profile, port: u16) -> Result<Arc<Hub>> {
        tokio::task::spawn_blocking(crate::service::capture_binary_identity).await??;
        crate::agent::harness::install_docs().await;
        crate::chat::context::load_harness_context().await;
        let store = profile.open_store()?;
        let host_id = crate::store_host_id(&store)?;
        crate::chat::manage::recover(&store);
        crate::fork::open_chat_fila::recover(&store)?;
        let identity = crate::remote::identity::Identity::load_or_create(&profile.data)?;
        let token = crate::new_token();
        let hub = Hub::new(store, host_id, identity, token, port);
        hub.start()?;
        crate::write_token_file(&hub.token)?;
        Ok(hub)
    }
}
