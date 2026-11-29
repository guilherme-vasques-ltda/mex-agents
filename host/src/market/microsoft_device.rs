use super::oauth::{self, OAuth};
use crate::{
    LockExt,
    api::devices::Caller,
    fork::conectores::oauth_binding::{self, Origin, StartIntent},
    hub::Hub,
    market::Connector,
};
use anyhow::{Result, anyhow, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::Instant;
use zeroize::Zeroizing;

const LOGIN: &str = "https://login.microsoftonline.com";
const VERIFICACAO: &str = "https://microsoft.com/devicelogin";
const VERIFICACAO_LINK: &str = "https://www.microsoft.com/link";
const GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const MAX_PENDENTES: usize = 16;
const MAX_TICKETS: usize = 128;
const RETENCAO_RESULTADO: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
pub(crate) enum Conta {
    Pessoal,
    Trabalho,
}

impl Conta {
    pub(crate) fn de(conta: &Connector) -> Option<Self> {
        let artefato = crate::fork::conectores::catalogo_local::da_conta(conta)?;
        match artefato.id() {
            "outlook.local" => Some(Self::Pessoal),
            "microsoft-365.local" => Some(Self::Trabalho),
            _ => None,
        }
    }

    fn autoridade(self) -> &'static str {
        match self {
            Self::Pessoal => "consumers",
            Self::Trabalho => "organizations",
        }
    }

    fn endpoint(self, metodo: &str) -> String {
        format!("{LOGIN}/{}/oauth2/v2.0/{metodo}", self.autoridade())
    }

    pub(super) async fn iniciar(self, id: &str, escopos: &[String]) -> Result<Login> {
        ensure!(uuid::Uuid::parse_str(id).is_ok(), "ID do app Entra inválido");
        ensure!(!escopos.is_empty(), "A conexão não tem permissões de leitura");
        let mut oauth =
            OAuth { client_id: id.to_owned(), token_endpoint: self.endpoint("devicecode"), ..Default::default() };
        let scope = escopo_graph(escopos);
        let (status, resposta) = oauth::token_post(&oauth, &[("scope", &scope)]).await?;
        ensure!(status.is_success(), "A Microsoft não iniciou o login. Confira o cadastro do app Entra.");
        oauth.token_endpoint = self.endpoint("token");
        Login::novo(oauth, escopos, resposta)
    }
}

fn escopo_graph(escopos: &[String]) -> String {
    let scope = escopos.iter().map(|s| format!("https://graph.microsoft.com/{s}")).collect::<Vec<_>>().join(" ");
    format!("{scope} offline_access")
}

pub(crate) fn conferir_prazo(conta: &Connector) -> Result<()> {
    if Conta::de(conta).is_some() {
        ensure!(
            conta.oauth.as_ref().and_then(|oauth| oauth.expires_at).is_some_and(|prazo| prazo > oauth::now()),
            "Credencial Microsoft expirada; reconecte a ponte"
        );
    }
    Ok(())
}

pub(crate) async fn credencial(
    hub: &Hub,
    conta: &Connector,
    intent: &crate::fork::conectores::oauth_runtime::RuntimeIntent,
    tipo: Conta,
) -> Result<Connector> {
    let oauth = conta.oauth.as_ref().filter(|o| o.signed_in()).ok_or_else(invalido)?;
    ensure!(
        oauth.token_endpoint == tipo.endpoint("token")
            && oauth.client_secret.is_none()
            && uuid::Uuid::parse_str(&oauth.client_id).is_ok(),
        "Cadastro Entra inválido"
    );
    let prazo = oauth.expires_at.ok_or_else(invalido)?;
    if oauth::now().saturating_add(120) < prazo {
        return intent.current(hub, conta);
    }
    let refresh = oauth.refresh_token.as_deref().ok_or_else(invalido)?;
    let escopos = super::contas::escopos_da_conta(conta)?.ok_or_else(invalido)?;
    let scope = escopo_graph(&escopos);
    let (status, resposta) =
        oauth::token_post(oauth, &[("grant_type", "refresh_token"), ("refresh_token", refresh), ("scope", &scope)])
            .await?;
    let atual = intent.current(hub, conta)?;
    ensure!(atual.oauth == conta.oauth, "Credencial Microsoft mudou durante a renovação");
    if status == reqwest::StatusCode::BAD_REQUEST && resposta["error"] == "invalid_grant" {
        oauth_binding::change_runtime(hub, conta, intent, |c| {
            ensure!(c.oauth == conta.oauth, "Credencial Microsoft mudou durante a renovação");
            let oauth = c.oauth.as_mut().ok_or_else(invalido)?;
            oauth.access_token.clear();
            oauth.refresh_token = None;
            oauth.expires_at = None;
            c.oauth_binding.as_mut().ok_or_else(invalido)?.reconnect();
            Ok(())
        })?;
        bail!("Entre novamente na conta Microsoft");
    }
    ensure!(status.is_success(), "Não foi possível renovar a credencial Microsoft");
    let autorizados = escopos.iter().map(|s| s.to_ascii_lowercase()).collect();
    escopos_validos(&resposta, &autorizados, false)?;
    let (salva, ()) = oauth_binding::change_runtime(hub, conta, intent, |c| {
        ensure!(c.oauth == conta.oauth, "Credencial Microsoft mudou durante a renovação");
        oauth::store_tokens(c, &resposta);
        Ok(())
    })?;
    Ok(salva)
}

#[derive(Default)]
pub(crate) struct Logins(Mutex<HashMap<String, Pendente>>);

struct Pendente {
    origem: Origin,
    vence: Instant,
    status: &'static str,
    cancelar: tokio::sync::watch::Sender<bool>,
}

impl Logins {
    pub(crate) fn status(&self, caller: &Caller, ticket: &str) -> Result<Value> {
        let logins = self.0.locked();
        let entry = logins.get(ticket).filter(|p| p.origem.matches(caller)).ok_or_else(invalido)?;
        let status = if entry.status == "pending" && Instant::now() >= entry.vence { "expired" } else { entry.status };
        Ok(json!({"status": status}))
    }

    fn registrar(&self, ticket: String, entrada: Pendente) -> Result<()> {
        let agora = Instant::now();
        let mut logins = self.0.locked();
        logins.retain(|_, p| p.vence > agora || (p.status == "authorized" && p.vence + RETENCAO_RESULTADO > agora));
        ensure!(
            logins.values().filter(|p| p.status == "pending").count() < MAX_PENDENTES,
            "Muitos logins Microsoft em andamento"
        );
        if logins.len() >= MAX_TICKETS {
            let antigo = logins
                .iter()
                .filter(|(_, p)| p.status != "pending")
                .min_by_key(|(_, p)| p.vence)
                .map(|(ticket, _)| ticket.clone())
                .ok_or_else(invalido)?;
            logins.remove(&antigo);
        }
        logins.insert(ticket, entrada);
        Ok(())
    }

    fn cancelar(&self, caller: &Caller, ticket: &str) -> Result<Value> {
        let mut logins = self.0.locked();
        let Some(entry) = logins.get_mut(ticket) else {
            ensure!(matches!(caller, Caller::Local), "Origem de login Microsoft inválida");
            return Ok(json!({"status": "cancelled"}));
        };
        ensure!(entry.origem.matches(caller), "Origem de login Microsoft inválida");
        if entry.status == "pending" {
            entry.status = "cancelled";
            entry.cancelar.send_replace(true);
        }
        Ok(json!({"status": entry.status}))
    }
}

pub(crate) fn dono_local(caller: &Caller) -> bool {
    cfg!(any(target_os = "linux", target_os = "macos"))
        && crate::environment::Environment::is_open()
        && matches!(caller, Caller::Local)
}

pub(crate) fn ficha(servico: &str) -> bool {
    matches!(servico, "outlook" | "microsoft-365")
}

pub(crate) fn instalado() -> Result<()> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        crate::fork::conectores::microsoft_artifact::instalado()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        bail!("Artefato Microsoft indisponível nesta plataforma")
    }
}

pub(crate) async fn rpc(hub: &Arc<Hub>, caller: &Caller, body: &Value) -> Result<Value> {
    rpc_com_verificador(hub, caller, body, async {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            crate::fork::conectores::microsoft_artifact::verificar_instalacao().await
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        {
            instalado()
        }
    })
    .await
}

async fn rpc_com_verificador(
    hub: &Arc<Hub>,
    caller: &Caller,
    body: &Value,
    verificar: impl Future<Output = Result<()>>,
) -> Result<Value> {
    if !dono_local(caller) {
        return Err(crate::api::devices::Forbidden.into());
    }
    let texto = |campo| body[campo].as_str().filter(|s| !s.is_empty() && s.len() <= 128).ok_or_else(invalido);
    match body["action"].as_str() {
        Some("status") => hub.microsoft_logins.status(caller, texto("ticket")?),
        Some("cancel") => hub.microsoft_logins.cancelar(caller, texto("ticket")?),
        Some("start") => {
            verificar.await?;
            crate::fork::propostas_catalogo::login::recusar_sem_marca(&hub.store.db.locked(), texto("id")?)?;
            let intent = StartIntent::capture(hub, caller, texto("id")?)?;
            super::vault::unlock_para(hub.clone(), caller).await?;
            let (origem, conta) = intent.begin_checked(hub, |c| {
                ensure!(Conta::de(c).is_some(), "A conta não usa login Microsoft");
                super::contas::escopos_da_conta(c)?.filter(|s| !s.is_empty()).ok_or_else(invalido)?;
                Ok(())
            })?;
            let tipo = Conta::de(&conta).ok_or_else(invalido)?;
            entrar(hub, origem, conta, tipo).await
        }
        _ => Err(invalido()),
    }
}

async fn entrar(hub: &Arc<Hub>, origem: Origin, conta: Connector, tipo: Conta) -> Result<Value> {
    let app = super::google_app::AppDaFicha::resolver(
        conta.servico.as_deref().ok_or_else(invalido)?,
        conta.tipo.as_deref().ok_or_else(invalido)?,
    )?
    .ler(&hub.store, &conta.space)?
    .ok_or_else(|| anyhow!(super::google_app::APP_DA_FICHA_AUSENTE))?;
    let escopos = super::contas::escopos_da_conta(&conta)?.ok_or_else(invalido)?;
    let login = tipo.iniciar(&app.client_id, &escopos).await?;
    oauth_binding::check(&hub.store, &conta, Some((hub, &origem)), || Ok(()))?;
    let ticket = uuid::Uuid::new_v4().to_string();
    let validade = i64::try_from(login.vence.saturating_duration_since(Instant::now()).as_millis())?;
    let result = json!({"callback":"device_code","url":login.url,"deviceCode":login.codigo,
        "deviceTicket":ticket,"expiresAt":crate::store::now_ms().saturating_add(validade)});
    let (cancelar, mut cancelado) = tokio::sync::watch::channel(false);
    hub.microsoft_logins.registrar(
        ticket.clone(),
        Pendente { origem: origem.clone(), vence: login.vence, status: "pending", cancelar },
    )?;
    let hub = Arc::downgrade(hub);
    tokio::spawn(async move {
        let result = tokio::select! {
            biased;
            _ = cancelado.wait_for(|stop| *stop) => return,
            resultado = login.aguardar() => resultado,
        };
        let Some(hub) = hub.upgrade() else { return };
        if let Some(p) = hub.microsoft_logins.0.locked().get_mut(&ticket)
            && p.status == "pending"
        {
            p.status =
                if result.and_then(|a| a.guardar(&hub, &origem, &conta)).is_ok() { "authorized" } else { "failed" };
        }
    });
    Ok(result)
}

pub(super) struct Login {
    pub codigo: String,
    pub url: &'static str,
    oauth: OAuth,
    device_code: Zeroizing<String>,
    escopos: BTreeSet<String>,
    intervalo: Duration,
    vence: Instant,
}

impl Login {
    fn novo(oauth: OAuth, escopos: &[String], mut resposta: Value) -> Result<Self> {
        let url = match resposta["verification_uri"].as_str() {
            Some(VERIFICACAO) => VERIFICACAO,
            Some(VERIFICACAO_LINK) => VERIFICACAO_LINK,
            _ => bail!("Endereço de login Microsoft inválido"),
        };
        let codigo = resposta["user_code"].as_str().ok_or_else(invalido)?;
        ensure!(
            (4..=24).contains(&codigo.len())
                && codigo.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-'),
            "Código de login Microsoft inválido",
        );
        let codigo = codigo.to_owned();
        let device_code = match resposta["device_code"].take() {
            Value::String(s) => Zeroizing::new(s),
            _ => return Err(invalido()),
        };
        ensure!(!device_code.is_empty() && device_code.len() <= 4096, "Código de dispositivo Microsoft inválido");
        let segundos = |campo: &str, max: u64| {
            resposta[campo].as_u64().filter(|n| (1..=max).contains(n)).map(Duration::from_secs).ok_or_else(invalido)
        };
        let validade = segundos("expires_in", 900)?;
        let intervalo = segundos("interval", 60)?;
        Ok(Self {
            codigo,
            url,
            oauth,
            device_code,
            intervalo,
            vence: Instant::now() + validade,
            escopos: escopos.iter().map(|s| s.to_ascii_lowercase()).collect(),
        })
    }

    pub(super) async fn aguardar(mut self) -> Result<Autorizacao> {
        loop {
            let proximo = Instant::now() + self.intervalo;
            ensure!(proximo < self.vence, "O código de login Microsoft expirou");
            tokio::time::sleep_until(proximo).await;
            let form = [("grant_type", GRANT), ("device_code", self.device_code.as_str())];
            let (status, resposta) = tokio::time::timeout_at(self.vence, oauth::token_post(&self.oauth, &form))
                .await
                .map_err(|_| anyhow!("O código de login Microsoft expirou"))??;
            match self.resultado(status, &resposta)? {
                Poll::Pronto => return self.autorizar(resposta),
                Poll::Aguardar => (),
                Poll::Reduzir => self.intervalo += Duration::from_secs(5),
            }
        }
    }

    fn autorizar(mut self, mut resposta: Value) -> Result<Autorizacao> {
        let take = |v: &mut Value| match v.take() {
            Value::String(s) => Ok(s),
            _ => Err(invalido()),
        };
        self.oauth.access_token = take(&mut resposta["access_token"])?;
        self.oauth.refresh_token = Some(take(&mut resposta["refresh_token"])?);
        self.oauth.expires_at =
            Some(oauth::now().saturating_add(resposta["expires_in"].as_u64().ok_or_else(invalido)?));
        Ok(Autorizacao { oauth: self.oauth, vence: self.vence })
    }

    fn resultado(&self, status: reqwest::StatusCode, resposta: &Value) -> Result<Poll> {
        if status.is_success() {
            escopos_validos(resposta, &self.escopos, true)?;
            return Ok(Poll::Pronto);
        }
        ensure!(status == reqwest::StatusCode::BAD_REQUEST, "Não foi possível concluir o login Microsoft");
        match resposta["error"].as_str() {
            Some("authorization_pending") => Ok(Poll::Aguardar),
            Some("slow_down") => Ok(Poll::Reduzir),
            Some("authorization_declined" | "access_denied") => bail!("O login Microsoft foi recusado"),
            Some("expired_token") => bail!("O código de login Microsoft expirou"),
            _ => Err(invalido()),
        }
    }
}

pub(super) struct Autorizacao {
    oauth: OAuth,
    vence: Instant,
}

impl Autorizacao {
    pub(super) fn guardar(self, hub: &Hub, origem: &Origin, conta: &Connector) -> Result<Connector> {
        let (salva, ()) = oauth_binding::change_com(
            &hub.store,
            conta,
            Some((hub, origem)),
            || {
                ensure!(Instant::now() < self.vence, "O código de login Microsoft expirou");
                Ok(())
            },
            |conta| {
                conta.oauth = Some(self.oauth);
                Ok(())
            },
            |db, salva| crate::fork::propostas_catalogo::login::recusar_sem_marca(db, &salva.id),
        )?;
        Ok(salva)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Poll {
    Aguardar,
    Reduzir,
    Pronto,
}

fn invalido() -> anyhow::Error {
    anyhow!("Resposta de login Microsoft inválida")
}

fn escopos_validos(resposta: &Value, autorizados: &BTreeSet<String>, exigir_refresh: bool) -> Result<()> {
    let scopes = resposta["scope"].as_str().ok_or_else(invalido)?;
    let mut graph = BTreeSet::new();
    for scope in scopes.split_ascii_whitespace() {
        if scope.eq_ignore_ascii_case("offline_access") {
            continue;
        }
        let scope = scope.strip_prefix("https://graph.microsoft.com/").unwrap_or(scope).to_ascii_lowercase();
        graph.insert(scope);
    }
    ensure!(&graph == autorizados, "O login Microsoft não confirmou exatamente as permissões de leitura solicitadas");
    let token =
        |campo: &str| resposta[campo].as_str().is_some_and(|s| !s.is_empty() && !s.chars().any(char::is_whitespace));
    ensure!(
        token("access_token")
            && (token("refresh_token") || (!exigir_refresh && resposta.get("refresh_token").is_none()))
            && resposta["token_type"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("Bearer"))
            && resposta["expires_in"].as_u64().is_some_and(|s| s > 0),
        "Resposta de credencial Microsoft inválida",
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    use reqwest::StatusCode;
    use serde_json::json;

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[tokio::test]
    async fn microsoft_login_recusa_hash_errado_antes_de_abrir_o_cofre() -> Result<()> {
        use std::{io::Write, sync::atomic::Ordering};

        if !crate::environment::Environment::is_open() {
            return Ok(());
        }
        let dir = tempfile::tempdir()?;
        let pin: Value = serde_json::from_str(include_str!("../../../packaging/softeria/pin.json"))?;
        let sistema = if cfg!(target_os = "macos") { "darwin" } else { "linux" };
        let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
        let node = pin["nodeVersion"].as_str().context("Versão Node ausente")?;
        let bundle = pin["version"].as_str().context("Versão Softeria ausente")?;
        let runtime = std::fs::File::create(dir.path().join(format!("node-v{node}-{sistema}-{arch}.gz")))?;
        let mut gzip = flate2::write::GzEncoder::new(runtime, flate2::Compression::default());
        gzip.write_all(b"runtime ficticio com hash divergente")?;
        gzip.finish()?;
        std::fs::write(dir.path().join(format!("softeria-{bundle}.tar.gz")), b"fixture")?;
        let hub = oauth_binding::tests::hub();
        let error = rpc_com_verificador(
            &hub,
            &Caller::Local,
            &json!({"action":"start","id":"fixture-microsoft"}),
            crate::fork::conectores::microsoft_artifact::verificar_instalacao_em(dir.path().to_owned()),
        )
        .await
        .expect_err("Login aceitou hash incorreto");
        assert_eq!(error.to_string(), "Integridade do runtime Node inválida");
        assert_eq!(hub.store.vault_unlock_attempts.load(Ordering::SeqCst), 0);
        assert!(hub.microsoft_logins.0.locked().is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn microsoft_cancelamento_pertence_ao_dono_e_interrompe_espera() {
        let logins = Logins::default();
        let (cancelar, mut espera) = tokio::sync::watch::channel(false);
        logins.0.locked().insert(
            "fixture".into(),
            Pendente {
                origem: Origin::Local,
                vence: Instant::now() + Duration::from_secs(30),
                status: "pending",
                cancelar,
            },
        );
        let aparelho = Caller::Device { key: "fixture".into(), scopes: Vec::new(), autoridade: None };
        assert!(logins.cancelar(&aparelho, "fixture").is_err());
        assert!(!*espera.borrow());
        assert_eq!(logins.cancelar(&Caller::Local, "fixture").unwrap()["status"], "cancelled");
        assert!(*espera.wait_for(|cancelada| *cancelada).await.unwrap());
        assert_eq!(logins.status(&Caller::Local, "fixture").unwrap()["status"], "cancelled");
        let reiniciado = Logins::default();
        assert!(reiniciado.status(&Caller::Local, "fixture").is_err());
        assert!(reiniciado.cancelar(&aparelho, "fixture").is_err());
        assert_eq!(reiniciado.cancelar(&Caller::Local, "fixture").unwrap()["status"], "cancelled");
    }

    #[test]
    fn microsoft_so_conta_pendentes_e_preserva_autorizacao_concluida() {
        let logins = Logins::default();
        let agora = Instant::now();
        let entrada = |status, vence| Pendente {
            origem: Origin::Local,
            vence,
            status,
            cancelar: tokio::sync::watch::channel(false).0,
        };
        logins.registrar("autorizado".into(), entrada("authorized", agora)).unwrap();
        let vence = agora + Duration::from_secs(60);
        for i in 0..MAX_PENDENTES {
            logins.registrar(format!("cancelado-{i}"), entrada("cancelled", vence)).unwrap();
        }
        for i in 0..MAX_PENDENTES {
            logins.registrar(format!("pendente-{i}"), entrada("pending", vence)).unwrap();
        }
        assert!(logins.registrar("excesso".into(), entrada("pending", vence)).is_err());
        assert_eq!(logins.status(&Caller::Local, "autorizado").unwrap()["status"], "authorized");
        assert_eq!(logins.status(&Caller::Local, "cancelado-0").unwrap()["status"], "cancelled");
    }

    fn desafio() -> Value {
        json!({"verification_uri": VERIFICACAO, "user_code":"TEST-0123", "device_code":"fixture-device",
            "expires_in":900, "interval":5})
    }

    #[tokio::test]
    async fn microsoft_device_code_rejeita_endereco_e_prazo_invalidos() {
        assert_eq!(Conta::Pessoal.autoridade(), "consumers");
        assert_eq!(Conta::Trabalho.autoridade(), "organizations");
        assert!(Conta::Pessoal.iniciar("fixture-invalid-id", &["Mail.Read".into()]).await.is_err());
        let mut resposta = desafio();
        resposta["verification_uri"] = json!("https://login.example.invalid");
        assert!(Login::novo(OAuth::default(), &[], resposta).is_err());
        let mut resposta = desafio();
        resposta["verification_uri"] = json!(VERIFICACAO_LINK);
        assert_eq!(Login::novo(OAuth::default(), &["Mail.Read".into()], resposta).unwrap().url, VERIFICACAO_LINK);
        let mut resposta = desafio();
        resposta["expires_in"] = json!(0);
        assert!(Login::novo(OAuth::default(), &[], resposta).is_err());
        let mut resposta = desafio();
        resposta["expires_in"] = json!(1);
        let login = Login::novo(OAuth::default(), &["Mail.Read".into()], resposta).unwrap();
        assert!(matches!(login.aguardar().await, Err(e) if e.to_string().contains("expirou")));
    }

    #[tokio::test]
    async fn microsoft_device_code_retem_resposta_ate_consentimento_exato() {
        let login = Login::novo(OAuth::default(), &["Mail.Read".into()], desafio()).unwrap();
        assert_eq!(login.codigo, "TEST-0123");
        assert_eq!(login.url, VERIFICACAO);
        let resultado = |erro| login.resultado(StatusCode::BAD_REQUEST, &json!({"error":erro}));
        assert_eq!(resultado("authorization_pending").unwrap(), Poll::Aguardar);
        assert_eq!(resultado("slow_down").unwrap(), Poll::Reduzir);
        assert!(resultado("authorization_declined").is_err());
        assert!(resultado("expired_token").is_err());
        let mut credencial = json!({"token_type":"Bearer","access_token":"fixture-access","refresh_token":"fixture-refresh",
            "scope":"https://graph.microsoft.com/Mail.Read offline_access", "expires_in":3600});
        assert_eq!(login.resultado(StatusCode::OK, &credencial).unwrap(), Poll::Pronto);
        credencial["scope"] = json!("Mail.Read Mail.ReadWrite");
        assert!(login.resultado(StatusCode::OK, &credencial).is_err());
        credencial["scope"] = json!("https://graph.example.invalid/Mail.Read");
        assert!(login.resultado(StatusCode::OK, &credencial).is_err());
    }

    #[tokio::test]
    async fn microsoft_device_code_guarda_so_na_conta_autorizada() {
        use crate::{LockExt, api::devices::Caller};
        let hub = oauth_binding::tests::hub();
        let primeiro = serde_json::from_value(json!({"id":"primeira","name":"Fixture A","oauth":{}})).unwrap();
        let segundo = serde_json::from_value(json!({"id":"segunda","name":"Fixture B","oauth":{}})).unwrap();
        crate::market::save_connectors(&hub.store, &[primeiro, segundo]).unwrap();
        let contas = crate::market::connectors(&hub.store).unwrap();
        let origem = Origin::capture(&hub, &Caller::Local).unwrap();
        let aprovar = |access: &str| {
            let login = Login::novo(OAuth::default(), &["Mail.Read".into()], desafio()).unwrap();
            let resposta = json!({"token_type":"Bearer","access_token":access,"refresh_token":"fixture-renew",
                "scope":"Mail.Read","expires_in":3600});
            assert_eq!(login.resultado(StatusCode::OK, &resposta).unwrap(), Poll::Pronto);
            login.autorizar(resposta).unwrap()
        };
        let a = aprovar("fixture-first").guardar(&hub, &origem, &contas[0]).unwrap();
        assert!(aprovar("fixture-late").guardar(&hub, &origem, &contas[0]).is_err());
        let b = aprovar("fixture-second").guardar(&hub, &origem, &contas[1]).unwrap();
        let guardadas = crate::market::connectors(&hub.store).unwrap();
        assert_eq!(guardadas[0].oauth, a.oauth);
        assert_eq!(guardadas[1].oauth, b.oauth);
        assert_ne!(guardadas[0].oauth, guardadas[1].oauth);
        let bruto: String =
            hub.store.db.locked().query_row("SELECT v FROM kv WHERE k='connectors'", [], |r| r.get(0)).unwrap();
        assert!(bruto.starts_with("vault:v1:"));
        for valor in ["fixture-first", "fixture-second", "fixture-renew"] {
            assert!(!bruto.contains(valor));
            assert!(!a.public().to_string().contains(valor));
            assert!(!b.public().to_string().contains(valor));
        }
    }

    #[test]
    fn microsoft_reconexao_exige_nova_liberacao_do_bot() {
        use crate::{LockExt, api::devices::Caller, market};
        let hub = oauth_binding::tests::hub();
        let outlook = serde_json::from_value(json!({
            "id":"outlook-fixture","name":"Outlook fixture","servico":"outlook","tipo":"outlook.local",
            "liberacoes":["email"],"oauth":{"accessToken":"fixture-before"}
        }))
        .unwrap();
        let outra = serde_json::from_value(json!({"id":"outra","name":"Outra fixture"})).unwrap();
        market::save_connectors(&hub.store, &[outlook, outra]).unwrap();
        let bot = serde_json::from_value(json!({
            "id":"bot-fixture","name":"Bot fixture","connectors":["outlook-fixture","outra"],
            "contaPadrao":{"outlook":"outlook-fixture"}
        }))
        .unwrap();
        hub.store.save_bot(&bot).unwrap();
        hub.store
            .db
            .locked()
            .execute_batch(
                "INSERT INTO mexerica_ferramenta_liberacoes(bot,conta,nome,digest,em)
                     VALUES('bot-fixture','outlook-fixture','list-mail-messages','fixture',0);
                 INSERT INTO mexerica_conta_inventario(conta,completo) VALUES('outlook-fixture',1);",
            )
            .unwrap();

        let (origem, conta) = StartIntent::capture(&hub, &Caller::Local, "outlook-fixture")
            .unwrap()
            .begin_checked(&hub, |c| {
                ensure!(matches!(Conta::de(c), Some(Conta::Pessoal)), "Fixture Microsoft inválida");
                Ok(())
            })
            .unwrap();
        assert!(!conta.oauth.as_ref().unwrap().signed_in());
        let login = Login::novo(OAuth::default(), &["Mail.Read".into()], desafio()).unwrap();
        let resposta = json!({"token_type":"Bearer","access_token":"fixture-after","refresh_token":"fixture-renew",
            "scope":"Mail.Read","expires_in":3600});
        assert_eq!(login.resultado(StatusCode::OK, &resposta).unwrap(), Poll::Pronto);
        let autorizada = login.autorizar(resposta).unwrap().guardar(&hub, &origem, &conta).unwrap();
        assert!(autorizada.oauth.as_ref().unwrap().signed_in());

        let bot = hub.store.bot("bot-fixture").unwrap().unwrap().config;
        assert_eq!(bot.connectors, ["outra"]);
        assert!(!bot.conta_padrao.contains_key("outlook"));
        let db = hub.store.db.locked();
        let liberacoes: i64 = db
            .query_row("SELECT count(*) FROM mexerica_ferramenta_liberacoes WHERE conta='outlook-fixture'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(liberacoes, 0);
        let completo: i64 = db
            .query_row("SELECT completo FROM mexerica_conta_inventario WHERE conta='outlook-fixture'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(completo, 0);
    }
}
