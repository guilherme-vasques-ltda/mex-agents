use super::{Atestado, Config, Desafio, Pedido};
use crate::fork::spaces::store as spaces;
use crate::remote::crypto;
use anyhow::{Result, ensure};
use ed25519_dalek::SigningKey;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

pub(crate) fn migrate(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS fork_composio_space_binding(
            local_id TEXT NOT NULL PRIMARY KEY,
            remote_id TEXT NOT NULL UNIQUE,
            local_key TEXT NOT NULL UNIQUE,
            owner_ref TEXT NOT NULL,
            hub_key TEXT NOT NULL,
            hub_generation INTEGER NOT NULL
        );",
    )?;
    let ids = {
        let mut stmt = tx.prepare("SELECT local_id FROM fork_composio_space_binding")?;
        stmt.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?
    };
    if !ids.is_empty() {
        let snapshot = spaces::read(&tx)?;
        for id in ids {
            if !snapshot.spaces.iter().any(|space| space.id == id) {
                apagar_do_space(&tx, &id)?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

pub(crate) fn apagar_do_space(db: &Connection, id: &str) -> Result<()> {
    db.execute("DELETE FROM fork_composio_space_binding WHERE local_id=?1", [id])?;
    Ok(())
}

pub(super) fn pedido(
    config: &Config,
    desafio: &Desafio,
    chave: &SigningKey,
    id: &str,
    emitido: i64,
    vence: i64,
) -> Result<Value> {
    let corpo = json!({"localSpaceKey": desafio.local_space_key});
    let hash = crypto::b64(&crypto::sha256(&[&serde_json::to_vec(&corpo)?]));
    let campos = [
        "mexerica-composio-request-v1",
        &config.ambiente,
        &config.registro.vinculo.titular,
        &desafio.hub_key,
        &desafio.hub_generation.to_string(),
        "POST",
        "/v1/composio/execution-spaces",
        "",
        id,
        "",
        &emitido.to_string(),
        &vence.to_string(),
        &hash,
    ];
    ensure!(campos.iter().all(|c| !c.contains('\0')), "transcrito inválido");
    let assinatura = crypto::b64(&crypto::sign(chave, campos.join("\0").as_bytes()));
    Ok(json!({
        "localSpaceKey": desafio.local_space_key,
        "hubProof": format!("v1..{id}..{emitido}.{vence}.{assinatura}"),
    }))
}

pub(super) fn gravar(db: &Connection, pedido: &Pedido, prova: &Atestado) -> Result<()> {
    let alteradas = db.execute(
        "INSERT INTO fork_composio_space_binding(local_id,remote_id,local_key,owner_ref,hub_key,hub_generation)
         VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(local_id) DO UPDATE SET local_id=excluded.local_id
         WHERE remote_id=excluded.remote_id AND local_key=excluded.local_key AND owner_ref=excluded.owner_ref
           AND hub_key=excluded.hub_key AND hub_generation=excluded.hub_generation",
        params![
            pedido.local_space_id,
            prova.space_id,
            prova.local_space_key,
            prova.owner_ref,
            prova.hub_key,
            prova.hub_generation
        ],
    )?;
    ensure!(alteradas == 1, "vínculo de Space divergente");
    Ok(())
}
