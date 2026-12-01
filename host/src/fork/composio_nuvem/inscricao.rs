use crate::remote::crypto;
use anyhow::{Context, Result, ensure};
use ed25519_dalek::SigningKey;
use rusqlite::{Connection, params};
use std::time::Instant;
use zeroize::Zeroizing;

mod canal;
pub(crate) mod execucao;
pub(crate) use canal::{call, call_a2};

const WORKER: &str = "mexerica-composio-enroll-worker-v2";
const APARELHO: &str = "mexerica-composio-enroll-device-v2";
const HUB: &str = "mexerica-composio-enroll-hub-v2";
const REGISTRO: &str = "mexerica-composio-pairing-record-v2";
const MAX_INTEIRO: i64 = 9_007_199_254_740_991;
const TTL_MS: i64 = 120_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Inscricao {
    Criacao,
    Reinscricao { geracao_revogada: i64 },
}

#[derive(Clone, PartialEq, Eq)]
struct Vinculo {
    ambiente: String,
    titular: String,
    aparelho: [u8; 32],
    geracao_ancora: i64,
    epoca_pareamento: i64,
}

#[derive(Clone)]
struct Desafio {
    ambiente: String,
    titular: String,
    hub: [u8; 32],
    aparelho: [u8; 32],
    geracao_ancora: i64,
    epoca_pareamento: i64,
    inscricao: Inscricao,
    nonce: [u8; 32],
    emitido: i64,
    vence: i64,
}

impl Desafio {
    fn bytes(&self, dominio: &str) -> Vec<u8> {
        let (operacao, anterior) = match self.inscricao {
            Inscricao::Criacao => ("create", 0),
            Inscricao::Reinscricao { geracao_revogada } => ("replace", geracao_revogada),
        };
        let campos = [
            dominio,
            &self.ambiente,
            &self.titular,
            &crypto::b64(&self.hub),
            &crypto::b64(&self.aparelho),
            &self.geracao_ancora.to_string(),
            &self.epoca_pareamento.to_string(),
            operacao,
            &anterior.to_string(),
            &crypto::b64(&self.nonce),
            &self.emitido.to_string(),
            &self.vence.to_string(),
        ];
        campos.join("\0").into_bytes()
    }

    fn conferir(&self, vinculo: &Vinculo, hub: &SigningKey, modo: Inscricao, agora: i64) -> Result<()> {
        for texto in [&self.ambiente, &self.titular] {
            ensure!(
                (1..=128).contains(&texto.len())
                    && texto.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
                "campo de inscrição inválido"
            );
        }
        ensure!(
            (1..=MAX_INTEIRO).contains(&self.geracao_ancora)
                && (1..=MAX_INTEIRO).contains(&self.epoca_pareamento)
                && match self.inscricao {
                    Inscricao::Criacao => true,
                    Inscricao::Reinscricao { geracao_revogada } => (1..=MAX_INTEIRO).contains(&geracao_revogada),
                },
            "geração de inscrição inválida"
        );
        ensure!(
            0 < self.emitido
                && self.emitido <= agora
                && agora < self.vence
                && self.vence <= MAX_INTEIRO
                && self.vence - self.emitido <= TTL_MS,
            "desafio fora da validade"
        );
        ensure!(
            self.ambiente == vinculo.ambiente
                && self.titular == vinculo.titular
                && self.aparelho == vinculo.aparelho
                && self.geracao_ancora == vinculo.geracao_ancora
                && self.epoca_pareamento == vinculo.epoca_pareamento
                && self.hub == hub.verifying_key().to_bytes()
                && self.inscricao == modo,
            "desafio fora do vínculo de inscrição"
        );
        Ok(())
    }
}

struct Pendente {
    vinculo: Vinculo,
    desafio: Desafio,
    observado: i64,
    iniciado: Instant,
    admitido: Option<([u8; 32], [u8; 32])>,
}

struct Confianca<'a> {
    admin: &'a [u8; 32],
    worker: &'a [u8; 32],
    chave_pareada: &'a [u8; 32],
    hub: &'a SigningKey,
    modo: Inscricao,
}

impl Pendente {
    fn aceitar_registrado(
        registro: &RegistroAparelho,
        confianca: &Confianca<'_>,
        vinculo: Vinculo,
        desafio: Desafio,
        prova_worker: &[u8; 64],
        agora: i64,
    ) -> Result<Self> {
        registro.conferir(confianca.admin, confianca.worker, confianca.chave_pareada, &vinculo, &desafio)?;
        let mut p = Self::aceitar(
            vinculo,
            desafio,
            Some(confianca.worker),
            prova_worker,
            confianca.hub,
            confianca.modo,
            agora,
        )?;
        p.admitido = Some((registro.chave_pareada, registro.dono));
        Ok(p)
    }

    fn aceitar(
        vinculo: Vinculo,
        desafio: Desafio,
        raiz: Option<&[u8; 32]>,
        prova_worker: &[u8; 64],
        hub: &SigningKey,
        modo: Inscricao,
        agora: i64,
    ) -> Result<Self> {
        desafio.conferir(&vinculo, hub, modo, agora)?;
        let raiz = raiz.context("sem raiz independente")?;
        ensure!(
            raiz != &desafio.hub && raiz != &desafio.aparelho && desafio.hub != desafio.aparelho,
            "as chaves de inscrição têm papéis distintos"
        );
        crypto::verify(raiz, &desafio.bytes(WORKER), prova_worker)?;
        Ok(Self { vinculo, desafio, observado: agora, iniciado: Instant::now(), admitido: None })
    }

    fn conferir_confirmacao(
        &self,
        atual: Option<&Vinculo>,
        hub: &SigningKey,
        prova_aparelho: &[u8; 64],
        agora: i64,
        decorrido_ms: u64,
    ) -> Result<()> {
        ensure!(atual == Some(&self.vinculo), "vínculo revogado ou alterado");
        let minimo = self.observado.saturating_add(i64::try_from(decorrido_ms)?);
        self.desafio.conferir(&self.vinculo, hub, self.desafio.inscricao, agora.max(minimo))?;
        crypto::verify(&self.vinculo.aparelho, &self.desafio.bytes(APARELHO), prova_aparelho)
    }

    fn consumir_on(
        &self,
        tx: &Connection,
        obter_vinculo: impl FnOnce(&Connection) -> Result<Option<Vinculo>>,
        hub: &SigningKey,
        prova_aparelho: &[u8; 64],
        agora: impl FnOnce() -> i64,
    ) -> Result<()> {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS fork_composio_desafios_consumidos(
               nonce BLOB PRIMARY KEY NOT NULL CHECK(length(nonce) = 32)
             ) STRICT;",
        )?;
        let atual = obter_vinculo(tx)?;
        let nonce = self.desafio.nonce;
        let decorrido_ms = u64::try_from(self.iniciado.elapsed().as_millis())?;
        self.conferir_confirmacao(atual.as_ref(), hub, prova_aparelho, agora(), decorrido_ms)?;
        ensure!(
            tx.execute("INSERT OR IGNORE INTO fork_composio_desafios_consumidos(nonce) VALUES(?1)", params![nonce])?
                == 1,
            "desafio já consumido"
        );
        Ok(())
    }

    #[cfg(test)]
    fn consumir(
        self,
        db: &mut Connection,
        obter_vinculo: impl FnOnce(&Connection) -> Result<Option<Vinculo>>,
        hub: &SigningKey,
        prova_aparelho: &[u8; 64],
        agora: impl FnOnce() -> i64,
    ) -> Result<[u8; 64]> {
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        self.consumir_on(&tx, obter_vinculo, hub, prova_aparelho, agora)?;
        tx.commit()?;
        Ok(crypto::sign(hub, &self.desafio.bytes(HUB)))
    }

    fn confirmar_pareado(
        self,
        hub: &crate::hub::Hub,
        caller: &crate::api::devices::Caller,
        obter_chave: impl FnOnce(&[u8; 32]) -> Result<SigningKey>,
        prova_aparelho: &[u8; 64],
        conferir_contexto: impl FnOnce(&Connection) -> Result<()>,
    ) -> Result<[u8; 64]> {
        use crate::fork::autoridade::Autoridade;

        let (chave, dono) = self.admitido.context("sem registro independente")?;
        conferir_titular(caller, &crypto::b64(&chave), &dono)?;
        let chave_hub = obter_chave(&self.desafio.hub)?;
        let vinculo = self.vinculo.clone();
        let autoridade = Autoridade::de_requisicao(caller).context("sem pedido pareado")?;
        Autoridade::proprio_with_db(hub, caller, |tx, geracao| {
            conferir_contexto(tx)?;
            self.consumir_on(
                tx,
                |_| Ok((geracao == Some(vinculo.epoca_pareamento)).then_some(vinculo)),
                &chave_hub,
                prova_aparelho,
                crate::store::now_ms,
            )
        })?;
        autoridade.com_saida(hub, None, || {
            let minimo = self.observado.saturating_add(i64::try_from(self.iniciado.elapsed().as_millis())?);
            self.desafio.conferir(
                &self.vinculo,
                &chave_hub,
                self.desafio.inscricao,
                crate::store::now_ms().max(minimo),
            )?;
            Ok(crypto::sign(&chave_hub, &self.desafio.bytes(HUB)))
        })?
    }
}

fn conferir_titular(caller: &crate::api::devices::Caller, chave_pareada: &str, dono: &[u8; 32]) -> Result<()> {
    use crate::api::devices::Caller;
    use crate::fork::{autoridade::Autoridade, sessao_clerk::vinculo::Papel};
    use crate::store::Scope;

    let autoridade = Autoridade::de_requisicao(caller).context("sem pedido pareado")?;
    let sessao = autoridade.sessao().context("sem sessão do titular")?;
    ensure!(
        (matches!(caller, Caller::Device { scopes, .. } if scopes.contains(&Scope::Control))
            || autoridade.inscricao_a2())
            && caller.device_key() == chave_pareada
            && sessao.papel() == Papel::Dono
            && &crypto::sha256(&[b"mexerica-composio-owner-v2\0", sessao.sub().as_bytes()]) == dono,
        "titular ou aparelho divergente"
    );
    Ok(())
}

fn chave_local(hub: &crate::hub::Hub, esperada: &[u8; 32]) -> Result<SigningKey> {
    let entry = keyring::Entry::new("app.mexerica.hub.composio-enrollment", &hub.identity.computer_id())
        .map_err(|_| anyhow::anyhow!("chave de inscrição indisponível"))?;
    chave_do_hub(&entry, esperada)
}

struct RegistroAparelho {
    vinculo: Vinculo,
    chave_pareada: [u8; 32],
    dono: [u8; 32],
    vence: i64,
    assinatura: [u8; 64],
}

impl RegistroAparelho {
    fn bytes(&self) -> Vec<u8> {
        let v = &self.vinculo;
        [
            REGISTRO,
            &v.ambiente,
            &v.titular,
            &crypto::b64(&self.chave_pareada),
            &crypto::b64(&v.aparelho),
            &crypto::b64(&self.dono),
            &v.geracao_ancora.to_string(),
            &v.epoca_pareamento.to_string(),
            &self.vence.to_string(),
        ]
        .join("\0")
        .into_bytes()
    }

    fn conferir(
        &self,
        raiz_admin: &[u8; 32],
        raiz_worker: &[u8; 32],
        chave_pareada: &[u8; 32],
        local: &Vinculo,
        desafio: &Desafio,
    ) -> Result<()> {
        ensure!(
            raiz_admin != raiz_worker
                && raiz_admin != chave_pareada
                && raiz_admin != &local.aparelho
                && raiz_admin != &desafio.hub
                && raiz_worker != chave_pareada
                && local.aparelho != *chave_pareada
                && desafio.hub != *chave_pareada
                && self.chave_pareada == *chave_pareada
                && self.vinculo == *local
                && (desafio.vence..=MAX_INTEIRO).contains(&self.vence),
            "registro independente inválido"
        );
        crypto::verify(raiz_admin, &self.bytes(), &self.assinatura)
    }
}

fn chave_do_hub(entry: &keyring::Entry, esperada: &[u8; 32]) -> Result<SigningKey> {
    let bytes = Zeroizing::new(entry.get_secret().map_err(|_| anyhow::anyhow!("chave de inscrição indisponível"))?);
    let privada: &[u8; 32] = bytes.as_slice().try_into().context("chave de inscrição inválida")?;
    let signing = SigningKey::from_bytes(privada);
    ensure!(&signing.verifying_key().to_bytes() == esperada, "chave de inscrição divergente");
    Ok(signing)
}

#[cfg(test)]
struct Cenario {
    desafio: Desafio,
    vinculo: Vinculo,
    raiz: SigningKey,
    aparelho: SigningKey,
    hub: SigningKey,
}

#[cfg(test)]
impl Cenario {
    fn novo() -> Self {
        let raiz = SigningKey::from_bytes(&crypto::random());
        let aparelho = SigningKey::from_bytes(&crypto::random());
        let hub = SigningKey::from_bytes(&crypto::random());
        let vinculo = Vinculo {
            ambiente: "teste".into(),
            titular: "titular_opaco".into(),
            aparelho: aparelho.verifying_key().to_bytes(),
            geracao_ancora: 1,
            epoca_pareamento: 2,
        };
        let desafio = Desafio {
            ambiente: vinculo.ambiente.clone(),
            titular: vinculo.titular.clone(),
            hub: hub.verifying_key().to_bytes(),
            aparelho: vinculo.aparelho,
            geracao_ancora: vinculo.geracao_ancora,
            epoca_pareamento: vinculo.epoca_pareamento,
            inscricao: Inscricao::Criacao,
            nonce: crypto::random(),
            emitido: 100,
            vence: 200,
        };
        Self { desafio, vinculo, raiz, aparelho, hub }
    }

    fn aceitar(&self, desafio: Desafio, modo: Inscricao, agora: i64) -> Result<Pendente> {
        let prova = crypto::sign(&self.raiz, &desafio.bytes(WORKER));
        Pendente::aceitar(
            self.vinculo.clone(),
            desafio,
            Some(&self.raiz.verifying_key().to_bytes()),
            &prova,
            &self.hub,
            modo,
            agora,
        )
    }
}

#[test]
fn inscricao_exige_assinaturas_independentes_e_vinculo_imutavel() {
    let c = Cenario::novo();
    let d = &c.desafio;
    let pendente = || c.aceitar(d.clone(), Inscricao::Criacao, 110).unwrap();
    let confirmacao = crypto::sign(&c.aparelho, &d.bytes(APARELHO));
    let mut db = Connection::open_in_memory().unwrap();
    let prova = pendente().consumir(&mut db, |_| Ok(Some(c.vinculo.clone())), &c.hub, &confirmacao, || 111).unwrap();
    crypto::verify(&d.hub, &d.bytes(HUB), &prova).unwrap();
    assert!(crypto::verify(&d.hub, &d.bytes(APARELHO), &prova).is_err());
    assert!(pendente().conferir_confirmacao(None, &c.hub, &confirmacao, 111, 1).is_err());
    for outro in [
        Vinculo { epoca_pareamento: 3, ..c.vinculo.clone() },
        Vinculo { geracao_ancora: 2, ..c.vinculo.clone() },
        Vinculo { titular: "outro".into(), ..c.vinculo.clone() },
    ] {
        assert!(pendente().conferir_confirmacao(Some(&outro), &c.hub, &confirmacao, 111, 1).is_err());
    }
    let sem_confirmacao = crypto::sign(&c.aparelho, &d.bytes(WORKER));
    assert!(pendente().conferir_confirmacao(Some(&c.vinculo), &c.hub, &sem_confirmacao, 111, 1).is_err());
    let prova_de_outra_chave = crypto::sign(&c.hub, &d.bytes(APARELHO));
    assert!(pendente().conferir_confirmacao(Some(&c.vinculo), &c.hub, &prova_de_outra_chave, 111, 1).is_err());
    assert!(pendente().conferir_confirmacao(Some(&c.vinculo), &c.hub, &confirmacao, 105, 90).is_err());
}

#[test]
fn inscricao_recusa_sem_raiz_sem_prazo_ou_com_troca_de_destino() {
    let c = Cenario::novo();
    let d = &c.desafio;
    let prova = crypto::sign(&c.raiz, &d.bytes(WORKER));
    let aderir =
        |desafio, raiz| Pendente::aceitar(c.vinculo.clone(), desafio, raiz, &prova, &c.hub, Inscricao::Criacao, 110);
    assert!(aderir(d.clone(), None).is_err());
    let chave_alheia = c.aparelho.verifying_key().to_bytes();
    let raiz = c.raiz.verifying_key().to_bytes();
    assert!(aderir(d.clone(), Some(&chave_alheia)).is_err());
    assert!(aderir(Desafio { nonce: crypto::random(), ..d.clone() }, Some(&raiz)).is_err());
    for outro in [
        Desafio { ambiente: "outro".into(), ..d.clone() },
        Desafio { titular: "outra_conta".into(), ..d.clone() },
        Desafio { hub: c.aparelho.verifying_key().to_bytes(), ..d.clone() },
        Desafio { aparelho: c.hub.verifying_key().to_bytes(), ..d.clone() },
        Desafio { epoca_pareamento: d.epoca_pareamento + 1, ..d.clone() },
        Desafio { vence: d.emitido + TTL_MS + 1, ..d.clone() },
    ] {
        assert!(c.aceitar(outro, Inscricao::Criacao, 110).is_err());
    }
    assert!(c.aceitar(d.clone(), Inscricao::Criacao, 99).is_err());
    assert!(c.aceitar(d.clone(), Inscricao::Criacao, d.vence).is_err());
}

#[test]
fn reinscricao_exige_geracao_revogada_exata() {
    let c = Cenario::novo();
    let modo = Inscricao::Reinscricao { geracao_revogada: 5 };
    let d = Desafio { inscricao: modo, ..c.desafio.clone() };
    assert!(c.aceitar(d.clone(), Inscricao::Criacao, 110).is_err());
    assert!(c.aceitar(d.clone(), Inscricao::Reinscricao { geracao_revogada: 4 }, 110).is_err());
    assert!(c.aceitar(d, modo, 110).is_ok());
}

#[test]
fn reinscricao_serializa_a_geracao_revogada_no_transcrito() {
    let d = Desafio {
        ambiente: "teste".into(),
        titular: "titular_opaco".into(),
        hub: [1; 32],
        aparelho: [2; 32],
        geracao_ancora: 6,
        epoca_pareamento: 19,
        inscricao: Inscricao::Reinscricao { geracao_revogada: 17 },
        nonce: [3; 32],
        emitido: 100,
        vence: 200,
    };
    let esperado = concat!(
        "mexerica-composio-enroll-worker-v2\0teste\0titular_opaco\0",
        "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE\0",
        "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI\0",
        "6\x0019\0replace\x0017\0",
        "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM\0",
        "100\x00200",
    );
    assert_eq!(d.bytes(WORKER), esperado.as_bytes());
}

#[test]
fn registro_independente_de_aparelho_e_exigido() {
    let c = Cenario::novo();
    let admin = SigningKey::from_bytes(&crypto::random());
    let chave_pareada = SigningKey::from_bytes(&crypto::random()).verifying_key().to_bytes();
    let mut registro = RegistroAparelho {
        vinculo: c.vinculo.clone(),
        chave_pareada,
        dono: crypto::sha256(&[b"mexerica-composio-owner-v2\0", b"ficticio"]),
        vence: 200,
        assinatura: [0; 64],
    };
    let adm = |r: &RegistroAparelho, chave: &[u8; 32]| {
        let admin_pub = admin.verifying_key().to_bytes();
        let worker_pub = c.raiz.verifying_key().to_bytes();
        Pendente::aceitar_registrado(
            r,
            &Confianca {
                admin: &admin_pub,
                worker: &worker_pub,
                chave_pareada: chave,
                hub: &c.hub,
                modo: Inscricao::Criacao,
            },
            c.vinculo.clone(),
            c.desafio.clone(),
            &crypto::sign(&c.raiz, &c.desafio.bytes(WORKER)),
            110,
        )
    };
    registro.assinatura = crypto::sign(&c.raiz, &registro.bytes());
    assert!(adm(&registro, &chave_pareada).is_err());
    registro.assinatura = crypto::sign(&admin, &registro.bytes());
    assert!(adm(&registro, &chave_pareada).is_ok());
    assert!(adm(&registro, &c.vinculo.aparelho).is_err());
    registro.vence = 199;
    registro.assinatura = crypto::sign(&admin, &registro.bytes());
    assert!(adm(&registro, &chave_pareada).is_err());
}

#[test]
fn consumo_resiste_a_corrida_e_reabertura_do_banco() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("consumo.sqlite");
    let mut c = Cenario::novo();
    c.desafio.vence = c.desafio.emitido + TTL_MS;
    let confirmar = || {
        let mut db = Connection::open(&path).unwrap();
        let pendente = c.aceitar(c.desafio.clone(), Inscricao::Criacao, 110).unwrap();
        let prova_aparelho = crypto::sign(&c.aparelho, &c.desafio.bytes(APARELHO));
        pendente.consumir(&mut db, |_| Ok(Some(c.vinculo.clone())), &c.hub, &prova_aparelho, || 111).is_ok()
    };
    let barreira = std::sync::Barrier::new(2);
    let correr = || {
        barreira.wait();
        confirmar()
    };
    std::thread::scope(|s| {
        let a = s.spawn(correr);
        let b = correr();
        assert_ne!(a.join().unwrap(), b);
    });
    assert!(!confirmar());
}

#[test]
fn chave_do_hub_nao_e_regenerada_quando_falta_ou_diverge() {
    let credencial = keyring::mock::MockCredential::default();
    let entry = keyring::Entry::new_with_credential(Box::new(credencial));
    let signing = SigningKey::from_bytes(&crypto::random());
    let publica = signing.verifying_key().to_bytes();
    assert!(chave_do_hub(&entry, &publica).is_err());
    entry.set_secret(signing.as_bytes()).unwrap();
    assert!(chave_do_hub(&entry, &publica).is_ok());
    assert!(chave_do_hub(&entry, &[0; 32]).is_err());
}
