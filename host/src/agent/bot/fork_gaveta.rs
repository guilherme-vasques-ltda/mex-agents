//! O x da gaveta no ator: para só a resposta e a fila desta conversa e aba, conferidas de novo aqui.
use super::{Actor, Queued, fork_fila::slot_of};
use crate::LockExt;
use crate::fork::gaveta::{Turno, Visto};
use crate::store::Lane;
use anyhow::Result;
use serde_json::{Value, json};

impl Actor {
    pub(super) async fn stop_reply(&mut self, space: &str, lane: &Lane, visto: Visto) -> Result<Value> {
        crate::fork::gaveta::conferir(&self.hub, space, &self.cfg.id, lane)?;
        let rt = self.hub.runtime(&self.cfg.id);
        let outro_turno = matches!(visto.turno, Turno::Viu(t) if t != rt.started_at);
        let do_outro_turno: Vec<String> =
            if outro_turno { rt.starting.iter().chain(&rt.message).cloned().collect() } else { Vec::new() };
        let da_aba = |e: &crate::store::Entry| {
            e.bot_id == lane.chat
                && e.session_id == lane.session_id()
                && e.created_at <= visto.ate
                && !do_outro_turno.contains(&e.id)
        };
        let ler = |id: &str| crate::store::Store::entry_on(&self.hub.store.db.locked(), id);
        let mut gravou = true;
        let mut ids = Vec::new();
        for q in &self.queue {
            match q {
                Queued::User { lane: l, entry_id, .. } if l == lane => match ler(entry_id) {
                    Ok(Some(e)) if !da_aba(&e) => {}
                    _ => ids.push(entry_id.clone()),
                },
                Queued::RestoreUser { entry_id, .. } => match ler(entry_id) {
                    Ok(Some(e)) if da_aba(&e) => ids.push(entry_id.clone()),
                    Ok(_) => {}
                    Err(_) => gravou = false,
                },
                _ => {}
            }
        }
        match self.hub.store.queued_user_entries_for_identity(&self.cfg.id) {
            Ok(entries) => {
                for e in entries {
                    if da_aba(&e) && !ids.contains(&e.id) {
                        ids.push(e.id);
                    }
                }
            }
            Err(_) => gravou = false,
        }
        let mut cancelados = Vec::new();
        for id in &ids {
            match ler(id) {
                Ok(Some(mut e)) if e.data["status"] == "queued" => {
                    e.data["status"] = "cancelled".into();
                    if self.hub.set_entry(id, &e.data).is_some() {
                        cancelados.push(id.clone());
                    } else {
                        gravou = false;
                    }
                }
                Ok(_) => cancelados.push(id.clone()),
                Err(_) => gravou = false,
            }
        }
        // Fail-closed: o que não gravou também sai da fila em memória; segue `queued` no banco para a próxima parada.
        self.queue.retain(
            |q| !matches!(q, Queued::User { entry_id, .. } | Queued::RestoreUser { entry_id, .. } if ids.contains(entry_id)),
        );
        for id in &ids {
            if cancelados.contains(id) {
                self.retidas.remove(id);
            } else {
                self.retidas.insert(id.clone());
            }
        }
        let slot = slot_of(&self.cfg.id, lane);
        let stopped = !outro_turno && self.stop_lane(lane, slot.as_deref()).await?;
        anyhow::ensure!(gravou, "stop_not_persisted");
        Ok(json!({"stopRequested": stopped, "entryIds": cancelados}))
    }
}

#[cfg(test)]
#[path = "fork_gaveta_tests.rs"]
mod tests;
