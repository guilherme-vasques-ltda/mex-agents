use crate::remote::crypto;
use anyhow::{Context, Result, ensure};
use ed25519_dalek::SigningKey;

const WORKER: &str = "mexerica-composio-enroll-worker-v1";
const APARELHO: &str = "mexerica-composio-enroll-device-v1";
const HUB: &str = "mexerica-composio-enroll-hub-v1";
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
    epoca_pareamento: u64,
}

#[derive(Clone)]
struct Desafio {
    ambiente: String,
    titular: String,
    hub: [u8; 32],
    aparelho: [u8; 32],
    geracao_ancora: i64,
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
}

impl Pendente {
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
        Ok(Self { vinculo, desafio, observado: agora })
    }

    fn confirmar(
        self,
        atual: Option<&Vinculo>,
        hub: &SigningKey,
        prova_aparelho: &[u8; 64],
        agora: i64,
        decorrido_ms: u64,
    ) -> Result<[u8; 64]> {
        ensure!(atual == Some(&self.vinculo), "vínculo revogado ou alterado");
        let minimo = self.observado.saturating_add(i64::try_from(decorrido_ms)?);
        self.desafio.conferir(&self.vinculo, hub, self.desafio.inscricao, agora.max(minimo))?;
        crypto::verify(&self.vinculo.aparelho, &self.desafio.bytes(APARELHO), prova_aparelho)?;
        Ok(crypto::sign(hub, &self.desafio.bytes(HUB)))
    }
}

struct Cenario {
    desafio: Desafio,
    vinculo: Vinculo,
    raiz: SigningKey,
    aparelho: SigningKey,
    hub: SigningKey,
}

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
    let prova = pendente().confirmar(Some(&c.vinculo), &c.hub, &confirmacao, 111, 1).unwrap();
    crypto::verify(&d.hub, &d.bytes(HUB), &prova).unwrap();
    assert!(crypto::verify(&d.hub, &d.bytes(APARELHO), &prova).is_err());
    assert!(pendente().confirmar(None, &c.hub, &confirmacao, 111, 1).is_err());
    for outro in [
        Vinculo { epoca_pareamento: 3, ..c.vinculo.clone() },
        Vinculo { geracao_ancora: 2, ..c.vinculo.clone() },
        Vinculo { titular: "outro".into(), ..c.vinculo.clone() },
    ] {
        assert!(pendente().confirmar(Some(&outro), &c.hub, &confirmacao, 111, 1).is_err());
    }
    let sem_confirmacao = crypto::sign(&c.aparelho, &d.bytes(WORKER));
    assert!(pendente().confirmar(Some(&c.vinculo), &c.hub, &sem_confirmacao, 111, 1).is_err());
    let prova_de_outra_chave = crypto::sign(&c.hub, &d.bytes(APARELHO));
    assert!(pendente().confirmar(Some(&c.vinculo), &c.hub, &prova_de_outra_chave, 111, 1).is_err());
    assert!(pendente().confirmar(Some(&c.vinculo), &c.hub, &confirmacao, 105, 90).is_err());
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
        inscricao: Inscricao::Reinscricao { geracao_revogada: 17 },
        nonce: [3; 32],
        emitido: 100,
        vence: 200,
    };
    let esperado = concat!(
        "mexerica-composio-enroll-worker-v1\0teste\0titular_opaco\0",
        "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE\0",
        "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI\0",
        "6\0replace\x0017\0",
        "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM\0",
        "100\x00200",
    );
    assert_eq!(d.bytes(WORKER), esperado.as_bytes());
}
