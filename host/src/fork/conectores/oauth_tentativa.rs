//! Marca de cancelado por tentativa de login.
//!
//! O app dá a cada tentativa um identificador próprio, antes de abrir qualquer página. Cancelar grava a marca aqui, sem
//! depender de a tentativa já estar registrada nem de descartar nada; o Hub confere a marca imediatamente antes de
//! gravar a credencial. Uma tentativa marcada nunca conclui, nem se o callback chegou antes do cancelamento.
use crate::LockExt;
use anyhow::{Result, bail};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// O método que conclui ou cancela um login; o cancelamento por tentativa não depende do cofre.
pub(crate) const FINISH: &str = "connectorSignInFinish";

/// Pedido só de cancelamento: sem `state`, com `error: "cancelado"`. Vale só para o método `FINISH`.
pub(crate) fn e_cancelamento(b: &Value) -> bool {
    b.get("state").is_none_or(Value::is_null) && b["error"] == "cancelado"
}

pub(crate) const CANCELADA: &str = "Este login foi cancelado. Inicie o login de novo.";
const RECUSA: &str = "O identificador da tentativa de login é inválido.";
const VALE_POR: Duration = Duration::from_secs(30 * 60);

type Marcas = Option<HashMap<String, Instant>>;

/// A trava da lista de marcas, segurada de ponto a ponto por quem vai gravar a credencial.
pub(crate) type Trava = RefCell<Option<MutexGuard<'static, Marcas>>>;

static CANCELADAS: Mutex<Marcas> = Mutex::new(None);

/// `tentativa` do pedido: ausente ou `null` é ausência; texto curto de letras, números, hífen e sublinhado vale; o resto recusa.
pub(crate) fn do_pedido(b: &Value) -> Result<Option<String>> {
    match b.get("tentativa") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(t))
            if (16..=64).contains(&t.len())
                && t.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') =>
        {
            Ok(Some(t.clone()))
        }
        _ => bail!(RECUSA),
    }
}

pub(crate) fn cancelar(tentativa: &str) {
    marcar(&mut CANCELADAS.locked(), tentativa);
}

/// Roda `baixa` com a lista de marcas travada e só marca a tentativa se `baixa` passar. Quem grava a credencial com
/// `viva_travando` segura a mesma trava: a gravação termina inteira antes da baixa ou encontra a marca.
pub(crate) fn cancelar_depois<T>(tentativa: &str, baixa: impl FnOnce() -> Result<T>) -> Result<T> {
    let mut marcas = CANCELADAS.locked();
    let valor = baixa()?;
    marcar(&mut marcas, tentativa);
    Ok(valor)
}

fn marcar(marcas: &mut Marcas, tentativa: &str) {
    let mapa = marcas.get_or_insert_with(HashMap::new);
    mapa.retain(|_, desde| desde.elapsed() < VALE_POR);
    mapa.insert(tentativa.to_owned(), Instant::now());
}

fn conferir(marcas: &Marcas, tentativa: &str) -> Result<()> {
    let cancelada = marcas.as_ref().and_then(|m| m.get(tentativa)).is_some_and(|desde| desde.elapsed() < VALE_POR);
    anyhow::ensure!(!cancelada, CANCELADA);
    Ok(())
}

pub(crate) fn viva(tentativa: Option<&str>) -> Result<()> {
    let Some(tentativa) = tentativa else { return Ok(()) };
    conferir(&CANCELADAS.locked(), tentativa)
}

/// Confere a marca e a mantém travada em `trava`: quem cancela espera quem grava terminar, então a gravação ou
/// vem antes do cancelamento ou nunca acontece. A trava cai quando `trava` sai de escopo.
pub(crate) fn viva_travando(tentativa: Option<&str>, trava: &Trava) -> Result<()> {
    let Some(tentativa) = tentativa else { return Ok(()) };
    let mut guarda = trava.borrow_mut();
    let marcas = guarda.get_or_insert_with(|| CANCELADAS.locked());
    conferir(marcas, tentativa)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn so_identificador_curto_e_simples_passa() {
        assert_eq!(do_pedido(&json!({})).unwrap(), None);
        assert_eq!(do_pedido(&json!({"tentativa": null})).unwrap(), None);
        assert!(do_pedido(&json!({"tentativa": "a1b2c3d4-e5f6-4789-8abc-def012345678"})).unwrap().is_some());
        for ruim in
            [json!(""), json!("curto"), json!("x".repeat(65)), json!("a b c d e f g h i j k l"), json!(7), json!(["a"])]
        {
            assert_eq!(do_pedido(&json!({"tentativa": ruim})).unwrap_err().to_string(), RECUSA);
        }
    }

    #[test]
    fn so_o_pedido_sem_state_e_com_cancelado_dispensa_o_cofre() {
        assert!(e_cancelamento(&json!({"tentativa": "x", "error": "cancelado"})));
        assert!(e_cancelamento(&json!({"state": null, "error": "cancelado"})));
        assert!(!e_cancelamento(&json!({"state": "s", "error": "cancelado"})));
        assert!(!e_cancelamento(&json!({"error": "outro"})));
        assert!(!e_cancelamento(&json!({"state": "s", "code": "c"})));
    }

    #[test]
    fn marcada_nao_vive_mais() {
        assert!(viva(None).is_ok());
        assert!(viva(Some("nunca-marcada-0000000")).is_ok());
        cancelar("marcada-unitaria-0001");
        assert_eq!(viva(Some("marcada-unitaria-0001")).unwrap_err().to_string(), CANCELADA);
    }

    #[test]
    fn cancelamento_recusado_nao_marca_e_o_aceito_espera_a_gravacao() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        assert!(cancelar_depois("recusada-unitaria-0001", || -> Result<()> { bail!("recusado") }).is_err());
        assert!(viva(Some("recusada-unitaria-0001")).is_ok());

        let tentativa = "travada-unitaria-0001";
        let trava = Trava::default();
        viva_travando(Some(tentativa), &trava).unwrap();
        let baixou = Arc::new(AtomicBool::new(false));
        let fio = {
            let baixou = baixou.clone();
            std::thread::spawn(move || {
                cancelar_depois(tentativa, || {
                    baixou.store(true, Ordering::SeqCst);
                    Ok(())
                })
            })
        };
        std::thread::sleep(Duration::from_millis(150));
        assert!(!baixou.load(Ordering::SeqCst), "a baixa espera quem está gravando");
        drop(trava);
        fio.join().unwrap().unwrap();
        assert!(baixou.load(Ordering::SeqCst));
        assert_eq!(viva(Some(tentativa)).unwrap_err().to_string(), CANCELADA);
    }
}
