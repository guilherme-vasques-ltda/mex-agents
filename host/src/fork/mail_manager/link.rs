//! Vínculo de leitura de uma caixa a uma conta de conector, referências de fio e cursores.
//! Tudo fica no Hub: ID de fio e page token do provedor nunca saem daqui.
use super::model::{Participant, Result, db_error};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

/// Prazo de um cursor de página.
const CURSOR_TTL_MS: i64 = 15 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub(crate) mailbox: String,
    pub(crate) connector: String,
    pub(crate) instance: String,
    pub(crate) binding_generation: String,
    pub(crate) generation: String,
}

fn handle() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| super::model::MailError::Storage)?;
    Ok(hex(&bytes))
}

fn forget(c: &Connection, generation: &str) -> Result<()> {
    for table in ["mail_manager_thread_refs", "mail_manager_cursors"] {
        c.execute(&format!("DELETE FROM {table} WHERE link_generation=?1"), [generation]).map_err(db_error)?;
    }
    Ok(())
}

/// Grava (ou troca) o vínculo da caixa com uma geração nova. O vínculo anterior, as referências
/// e os cursores dele deixam de valer. Quem chama já conferiu a conta e o plugin.
pub(crate) fn save(
    c: &Connection,
    mailbox: &str,
    connector: &str,
    instance: &str,
    binding_generation: &str,
) -> Result<String> {
    if let Some(old) = of_mailbox(c, mailbox)? {
        forget(c, &old.generation)?;
    }
    let generation = uuid::Uuid::new_v4().to_string();
    c.execute(
        "INSERT INTO mail_manager_links(mailbox_id,connector,instance,binding_generation,generation)
         VALUES(?1,?2,?3,?4,?5) ON CONFLICT(mailbox_id) DO UPDATE SET connector=excluded.connector,
         instance=excluded.instance,binding_generation=excluded.binding_generation,generation=excluded.generation",
        params![mailbox, connector, instance, binding_generation, generation],
    )
    .map_err(db_error)?;
    Ok(generation)
}

/// Desfaz o vínculo da caixa, se houver, com as referências e os cursores dele.
pub(crate) fn remove(c: &Connection, mailbox: &str) -> Result<()> {
    if let Some(old) = of_mailbox(c, mailbox)? {
        forget(c, &old.generation)?;
    }
    c.execute("DELETE FROM mail_manager_links WHERE mailbox_id=?1", [mailbox]).map(drop).map_err(db_error)
}

/// Desfaz todos os vínculos (plugin desligado).
pub(crate) fn remove_all(c: &Connection) -> Result<()> {
    for table in ["mail_manager_thread_refs", "mail_manager_cursors", "mail_manager_links"] {
        c.execute(&format!("DELETE FROM {table}"), []).map_err(db_error)?;
    }
    Ok(())
}

pub(crate) fn of_mailbox(c: &Connection, mailbox: &str) -> Result<Option<Link>> {
    c.query_row(
        "SELECT mailbox_id,connector,instance,binding_generation,generation FROM mail_manager_links WHERE mailbox_id=?1",
        [mailbox],
        |r| {
            Ok(Link {
                mailbox: r.get(0)?,
                connector: r.get(1)?,
                instance: r.get(2)?,
                binding_generation: r.get(3)?,
                generation: r.get(4)?,
            })
        },
    )
    .optional()
    .map_err(db_error)
}

/// A conta está presa a uma caixa: nenhum outro caminho do Hub pode usá-la.
pub(crate) fn in_custody(c: &Connection, connector: &str) -> Result<bool> {
    c.query_row("SELECT EXISTS(SELECT 1 FROM mail_manager_links WHERE connector=?1)", [connector], |r| r.get(0))
        .map_err(db_error)
}

/// O mesmo vínculo continua gravado e o plugin continua ligado.
pub(crate) fn current(c: &Connection, link: &Link) -> Result<bool> {
    Ok(super::store::enabled(c)? && of_mailbox(c, &link.mailbox)?.as_ref() == Some(link))
}

pub(crate) fn mint_thread(c: &Connection, generation: &str, thread: &str) -> Result<String> {
    if thread.is_empty() {
        return Err(super::model::MailError::Invalid);
    }
    c.execute(
        "INSERT INTO mail_manager_thread_refs(handle,link_generation,thread_id) VALUES(?1,?2,?3)
         ON CONFLICT(link_generation,thread_id) DO NOTHING",
        params![handle()?, generation, thread],
    )
    .map_err(db_error)?;
    c.query_row(
        "SELECT handle FROM mail_manager_thread_refs WHERE link_generation=?1 AND thread_id=?2",
        params![generation, thread],
        |r| r.get(0),
    )
    .map_err(db_error)
}

pub(crate) fn resolve_thread(c: &Connection, generation: &str, handle: &str) -> Result<Option<String>> {
    c.query_row(
        "SELECT thread_id FROM mail_manager_thread_refs WHERE handle=?1 AND link_generation=?2",
        params![handle, generation],
        |r| r.get(0),
    )
    .optional()
    .map_err(db_error)
}

pub(crate) fn query_digest(query: &str) -> String {
    hex(&Sha256::digest(query.as_bytes()))
}

pub(crate) fn save_cursor(
    c: &Connection,
    who: &Participant,
    generation: &str,
    query: &str,
    token: &str,
    now: i64,
) -> Result<String> {
    c.execute("DELETE FROM mail_manager_cursors WHERE expires<=?1", [now]).map_err(db_error)?;
    let handle = handle()?;
    c.execute(
        "INSERT INTO mail_manager_cursors(handle,participant_kind,participant_id,link_generation,query_digest,page_token,expires)
         VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![handle, who.kind(), who.id(), generation, query_digest(query), token, now + CURSOR_TTL_MS],
    )
    .map_err(db_error)?;
    Ok(handle)
}

/// Page token do cursor, só para o mesmo participante, vínculo e busca, dentro do prazo.
pub(crate) fn cursor(
    c: &Connection,
    handle: &str,
    who: &Participant,
    generation: &str,
    query: &str,
    now: i64,
) -> Result<Option<String>> {
    c.query_row(
        "SELECT page_token FROM mail_manager_cursors WHERE handle=?1 AND participant_kind=?2 AND participant_id=?3
         AND link_generation=?4 AND query_digest=?5 AND expires>?6",
        params![handle, who.kind(), who.id(), generation, query_digest(query), now],
        |r| r.get(0),
    )
    .optional()
    .map_err(db_error)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
        out
    })
}
