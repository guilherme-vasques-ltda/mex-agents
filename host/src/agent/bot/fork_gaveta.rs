//! O x da gaveta no ator: para só a resposta e a fila desta conversa e aba, conferidas de novo aqui.
use super::{Actor, Queued, fork_fila::slot_of};
use crate::store::Lane;
use anyhow::Result;
use serde_json::{Value, json};

impl Actor {
    pub(super) async fn stop_reply(&mut self, space: &str, lane: &Lane) -> Result<Value> {
        crate::fork::gaveta::conferir(&self.hub, space, &self.cfg.id, lane)?;
        let da_aba = |e: &crate::store::Entry| e.bot_id == lane.chat && e.session_id == lane.session_id();
        let mut ids: Vec<String> = self
            .queue
            .iter()
            .filter_map(|q| match q {
                Queued::User { lane: l, entry_id, .. } if l == lane => Some(entry_id.clone()),
                Queued::RestoreUser { entry_id, .. } => self.hub.store.entry(entry_id).filter(da_aba).map(|e| e.id),
                _ => None,
            })
            .collect();
        for e in self.hub.store.queued_user_entries_for_identity(&self.cfg.id)? {
            if da_aba(&e) && !ids.contains(&e.id) {
                ids.push(e.id);
            }
        }
        self.queue.retain(
            |q| !matches!(q, Queued::User { entry_id, .. } | Queued::RestoreUser { entry_id, .. } if ids.contains(entry_id)),
        );
        for id in &ids {
            if let Some(mut e) = self.hub.store.entry(id)
                && e.data["status"] == "queued"
            {
                e.data["status"] = "cancelled".into();
                self.hub.set_entry(id, &e.data);
            }
        }
        let slot = slot_of(&self.cfg.id, lane);
        let stopped = self.stop_lane(lane, slot.as_deref()).await;
        Ok(json!({"stopRequested": stopped, "entryIds": ids}))
    }
}

#[cfg(test)]
#[path = "fork_gaveta_tests.rs"]
mod tests;
