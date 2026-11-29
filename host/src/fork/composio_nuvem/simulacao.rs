use super::{CatalogoNuvem, Indisponivel, Worker, WorkerDesligado, catalogo};
use crate::fork::aprovacao_escrita::{self as portao, Desfecho, Fase, Pedido};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::cell::Cell;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Falha {
    Indisponivel,
    Negada,
    Incerta,
}

struct Conta<'a> {
    titular: &'a str,
    space: &'a str,
    toolkit: &'a str,
    alias: Uuid,
    geracao: Uuid,
    ativa: bool,
    escopos: Option<&'a [&'a str]>,
    bots: &'a [&'a str],
}

struct Contexto<'a> {
    titular: &'a str,
    space: &'a str,
    bot: &'a str,
    conversa: &'a str,
    execucao: &'a str,
    conta: Uuid,
}

#[derive(Clone, Copy)]
enum Acao {
    LerAgenda,
    CriarEvento,
}

impl Acao {
    fn regra(self) -> (&'static str, &'static str, bool) {
        match self {
            Self::LerAgenda => ("sim_ler_agenda", "sim_agenda_leitura", false),
            Self::CriarEvento => ("sim_criar_evento", "sim_agenda_escrita", true),
        }
    }
}

pub(crate) struct PedidoWorker<'a> {
    toolkit: &'a str,
    acao: &'a str,
    conta: Uuid,
    argumentos: &'a Value,
    requisicao: Uuid,
}

struct Execucao<'a> {
    contas: &'a [Conta<'a>],
    contexto: &'a Contexto<'a>,
    acao: Acao,
    argumentos: &'a Value,
    requisicao: Uuid,
}

impl Execucao<'_> {
    fn escrita(&self) -> bool {
        self.acao.regra().2
    }

    fn executar(&self, db: &Connection, worker: &impl Worker) -> Result<Value, Falha> {
        let (nome, escopo, _) = self.acao.regra();
        let ctx = self.contexto;
        let mut selecionadas =
            self.contas.iter().filter(|c| c.alias == ctx.conta && c.titular == ctx.titular && c.space == ctx.space);
        let c = selecionadas.next().ok_or(Falha::Negada)?;
        if ctx.titular.is_empty()
            || ctx.execucao.is_empty()
            || ctx.conversa.is_empty()
            || !c.ativa
            || selecionadas.next().is_some()
            || !c.bots.contains(&ctx.bot)
            || !c.escopos.is_some_and(|s| s.contains(&escopo))
            || !self.argumentos.is_object()
        {
            return Err(Falha::Negada);
        }
        if !worker.catalogo()?.contains(&c.toolkit) || c.toolkit != "googlesuper" {
            return Err(Falha::Negada);
        }
        let conta = c.alias.to_string();
        let geracao = c.geracao.to_string();
        let pedido = Pedido {
            bot: ctx.bot,
            lane: ctx.conversa,
            run: None,
            execucao: ctx.execucao,
            conta: &conta,
            geracao: &geracao,
            ferramenta: nome,
            argumentos: self.argumentos,
        };
        let id = self.requisicao.to_string();
        if self.escrita() {
            for fase in [Fase::Conferir, Fase::Consumir] {
                if !portao::admitir(db, &pedido, &id, fase, crate::store::now_ms()).unwrap_or(false) {
                    return Err(Falha::Negada);
                }
            }
        }
        let resultado = worker.executar(&PedidoWorker {
            toolkit: c.toolkit,
            acao: nome,
            conta: c.alias,
            argumentos: self.argumentos,
            requisicao: self.requisicao,
        });
        if self.escrita() {
            let estado = match &resultado {
                Ok(_) => Desfecho::Concluida,
                Err(Falha::Incerta) => Desfecho::Incerta,
                Err(_) => Desfecho::Falha,
            };
            if !portao::assentar(db, &id, estado, crate::store::now_ms()).unwrap_or(false) {
                return Err(Falha::Incerta);
            }
        }
        resultado
    }
}

impl From<Indisponivel> for Falha {
    fn from(_: Indisponivel) -> Self {
        Self::Indisponivel
    }
}

#[derive(Default)]
struct Simulado {
    envios: Cell<usize>,
    incerta: bool,
}

impl Worker for Simulado {
    fn catalogo(&self) -> Result<&[&str], Indisponivel> {
        Ok(&["googlesuper", "microsoft", "nao-curado"])
    }

    fn executar(&self, pedido: &PedidoWorker<'_>) -> Result<Value, Falha> {
        assert_eq!(pedido.toolkit, "googlesuper");
        assert!(matches!(pedido.acao, "sim_ler_agenda" | "sim_criar_evento"));
        assert!(pedido.argumentos.is_object());
        assert_ne!(pedido.conta, pedido.requisicao);
        self.envios.set(self.envios.get() + 1);
        if self.incerta { Err(Falha::Incerta) } else { Ok(json!({"simulado": true})) }
    }
}

fn fixture() -> (Connection, Conta<'static>, Contexto<'static>) {
    let db = Connection::open_in_memory().unwrap();
    portao::migrate(&db).unwrap();
    let alias = Uuid::new_v4();
    (
        db,
        Conta {
            titular: "titular-ficticio",
            space: "pessoal",
            toolkit: "googlesuper",
            alias,
            geracao: Uuid::new_v4(),
            ativa: true,
            escopos: Some(&["sim_agenda_leitura", "sim_agenda_escrita"]),
            bots: &["bot"],
        },
        Contexto {
            titular: "titular-ficticio",
            space: "pessoal",
            bot: "bot",
            conversa: "conversa",
            execucao: "sessao-motor",
            conta: alias,
        },
    )
}

#[test]
fn catalogo_so_substitui_origem_autorizada_e_vigente() {
    let servicos = vec![
        json!({"id": "google-gerenciado", "fonte": "composio", "conectavel": true, "conferenciaVigente": true}),
        json!({"id": "microsoft-gerenciado", "fonte": "composio", "conectavel": true, "conferenciaVigente": false}),
        json!({"id": "gmail", "fonte": "mexerica"}),
        json!({"id": "canva", "fonte": "mexerica"}),
    ];
    let projetar = |c: CatalogoNuvem| serde_json::to_value(c).unwrap();
    assert_eq!(projetar(catalogo(&WorkerDesligado, &servicos)), json!({"disponivel": false, "substituicoes": []}));
    let proje = projetar(catalogo(&Simulado::default(), &servicos));
    assert_eq!(
        proje,
        json!({"disponivel": true, "substituicoes": [{
            "gerenciado": "google-gerenciado", "proprios": ["gmail", "google-agenda", "google-drive", "google-docs", "google-planilhas"]
        }]})
    );
    assert_eq!(servicos[2]["id"], "gmail");
    assert_eq!(servicos[3]["id"], "canva");
}

#[test]
fn leitura_exige_conta_e_vinculo_do_titular_e_escopo_confirmado() {
    let (db, conta, ctx) = fixture();
    let worker = Simulado::default();
    let args = json!({});
    let pedido = Execucao {
        contas: std::slice::from_ref(&conta),
        contexto: &ctx,
        acao: Acao::LerAgenda,
        argumentos: &args,
        requisicao: Uuid::new_v4(),
    };
    assert_eq!(pedido.executar(&db, &WorkerDesligado), Err(Falha::Indisponivel));
    for outro in [
        Contexto { titular: "", ..ctx },
        Contexto { titular: "outro-titular", ..ctx },
        Contexto { conta: Uuid::new_v4(), ..ctx },
        Contexto { bot: "sem-vinculo", ..ctx },
        Contexto { space: "outro-space", ..ctx },
    ] {
        assert_eq!(Execucao { contexto: &outro, ..pedido }.executar(&db, &worker), Err(Falha::Negada));
    }
    for outra in
        [Conta { ativa: false, ..conta }, Conta { escopos: None, ..conta }, Conta { escopos: Some(&[]), ..conta }]
    {
        assert_eq!(Execucao { contas: &[outra], ..pedido }.executar(&db, &worker), Err(Falha::Negada));
    }
    assert_eq!(worker.envios.get(), 0);
    assert_eq!(pedido.executar(&db, &worker), Ok(json!({"simulado": true})));
    assert_eq!(worker.envios.get(), 1);
}

#[test]
fn escrita_usa_portao_real_e_nao_reenvia_resultado_incerto() {
    let (mut db, conta, ctx) = fixture();
    let worker = Simulado { incerta: true, ..Simulado::default() };
    let args = json!({"titulo": "Evento de teste"});
    let chamada = Execucao {
        contas: std::slice::from_ref(&conta),
        contexto: &ctx,
        acao: Acao::CriarEvento,
        argumentos: &args,
        requisicao: Uuid::new_v4(),
    };
    assert_eq!(chamada.executar(&db, &worker), Err(Falha::Negada));
    let tx = db.transaction().unwrap();
    portao::conceder(
        &tx,
        "cartao-simulado",
        None,
        &Pedido {
            bot: ctx.bot,
            lane: ctx.conversa,
            run: None,
            execucao: ctx.execucao,
            conta: &conta.alias.to_string(),
            geracao: &conta.geracao.to_string(),
            ferramenta: Acao::CriarEvento.regra().0,
            argumentos: &args,
        },
        portao::Aprovador::Hub,
        crate::store::now_ms(),
    )
    .unwrap();
    tx.commit().unwrap();
    assert_eq!(
        Execucao { argumentos: &json!({"titulo": "Outro"}), ..chamada }.executar(&db, &worker),
        Err(Falha::Negada)
    );
    let reconectada = Conta { geracao: Uuid::new_v4(), ..conta };
    assert_eq!(Execucao { contas: &[reconectada], ..chamada }.executar(&db, &worker), Err(Falha::Negada));
    assert_eq!(worker.envios.get(), 0);
    assert_eq!(chamada.executar(&db, &worker), Err(Falha::Incerta));
    let incertas = portao::varrer(&db, crate::store::now_ms(), false).unwrap();
    assert_eq!(incertas.len(), 1);
    assert_eq!(incertas[0].ferramenta, Acao::CriarEvento.regra().0);
    assert_eq!(chamada.executar(&db, &worker), Err(Falha::Negada));
    assert_eq!(Execucao { requisicao: Uuid::new_v4(), ..chamada }.executar(&db, &worker), Err(Falha::Negada));
    assert_eq!(worker.envios.get(), 1);
}
