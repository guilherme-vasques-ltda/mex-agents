//! O x da gaveta no ator: para só a resposta e a fila desta conversa e aba, conferidas de novo aqui.
use super::{Actor, Queued, fork_fila::slot_of};
use crate::LockExt;
use crate::store::Lane;
use anyhow::Result;
use serde_json::{Value, json};

impl Actor {
    pub(super) async fn stop_reply(&mut self, space: &str, lane: &Lane) -> Result<Value> {
        crate::fork::gaveta::conferir(&self.hub, space, &self.cfg.id, lane)?;
        let da_aba = |e: &crate::store::Entry| e.bot_id == lane.chat && e.session_id == lane.session_id();
        let ler = |id: &str| {
            crate::store::Store::entry_on(&self.hub.store.db.locked(), id)
                .map_err(|_| anyhow::anyhow!("stop_not_persisted"))
        };
        let mut ids = Vec::new();
        for q in &self.queue {
            match q {
                Queued::User { lane: l, entry_id, .. } if l == lane => ids.push(entry_id.clone()),
                Queued::RestoreUser { entry_id, .. } if ler(entry_id)?.is_some_and(|e| da_aba(&e)) => {
                    ids.push(entry_id.clone());
                }
                _ => {}
            }
        }
        for e in self.hub.store.queued_user_entries_for_identity(&self.cfg.id)? {
            if da_aba(&e) && !ids.contains(&e.id) {
                ids.push(e.id);
            }
        }
        let mut falhas = Vec::new();
        for id in &ids {
            if let Some(mut e) = ler(id)?
                && e.data["status"] == "queued"
            {
                e.data["status"] = "cancelled".into();
                if self.hub.set_entry(id, &e.data).is_none() {
                    falhas.push(id.clone());
                }
            }
        }
        ids.retain(|id| !falhas.contains(id));
        self.queue.retain(
            |q| !matches!(q, Queued::User { entry_id, .. } | Queued::RestoreUser { entry_id, .. } if ids.contains(entry_id)),
        );
        let slot = slot_of(&self.cfg.id, lane);
        let stopped = self.stop_lane(lane, slot.as_deref()).await?;
        anyhow::ensure!(falhas.is_empty(), "stop_not_persisted");
        Ok(json!({"stopRequested": stopped, "entryIds": ids}))
    }
}

#[cfg(test)]
#[path = "fork_gaveta_tests.rs"]
mod tests;
