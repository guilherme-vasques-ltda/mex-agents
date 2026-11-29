use crate::LockExt;
use crate::chat::memory::{history_cut_lane_on, profile};
use crate::store::{Lane, Store};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize, Serialize, PartialEq, Eq)]
struct Binding {
    person: String,
    cutoff: i64,
}

#[derive(Deserialize, Serialize)]
struct Session {
    thread: String,
    fingerprint: String,
    binding: Binding,
}

pub(super) struct Catalog<'a> {
    store: &'a Store,
    lane: &'a Lane,
    entry_id: &'a str,
    account: &'a str,
    key: String,
    tools: Value,
    fingerprint: String,
    binding: Binding,
    previous: Option<Session>,
}

fn read_binding(db: &Connection, lane: &Lane, entry_id: &str) -> Result<Binding> {
    let person = Store::entry_on(db, entry_id)?
        .filter(|entry| {
            entry.bot_id == lane.chat
                && entry.session_id == lane.session_id()
                && entry.data["contentOrigin"]["ingress"]["caller"] == "local"
                && entry.data["contentOrigin"].get("hubOrigin").is_none()
        })
        .and_then(|entry| profile::author(&entry))
        .ok_or_else(|| anyhow::anyhow!("open_chat_cancelled"))?;
    let context_start: Option<i64> = db
        .query_row(
            "SELECT context_start_seq FROM donna_space_conversations WHERE id=?1 AND bot_id=?2",
            params![lane.session_id(), lane.chat],
            |row| row.get(0),
        )
        .optional()?;
    Ok(Binding { person, cutoff: history_cut_lane_on(db, lane)?.max(context_start.unwrap_or_default()) })
}

impl<'a> Catalog<'a> {
    pub(super) fn read(
        store: &'a Store,
        key: &str,
        lane: &'a Lane,
        entry_id: &'a str,
        account: &'a str,
        tools: Value,
    ) -> Result<Self> {
        let key = format!("{key}.hub-v4");
        let binding = read_binding(&store.db.locked(), lane, entry_id)?;
        let previous = store.kv_read(&key)?.map(|value| serde_json::from_str::<Session>(&value)).transpose()?;
        let fingerprint = crate::remote::crypto::b64(&crate::remote::crypto::sha256(&[&serde_json::to_vec(&tools)?]));
        Ok(Self { store, lane, entry_id, account, key, tools, fingerprint, binding, previous })
    }

    pub(super) fn binding(&self) -> Value {
        json!(self.binding)
    }

    pub(super) fn key(&self) -> &str {
        &self.key
    }

    pub(super) fn resume(&self) -> Option<&str> {
        self.previous
            .as_ref()
            .filter(|previous| previous.binding == self.binding && previous.fingerprint == self.fingerprint)
            .map(|previous| previous.thread.as_str())
    }

    pub(super) fn previous_id(&self) -> Option<&str> {
        self.previous.as_ref().map(|previous| previous.thread.as_str())
    }

    pub(super) fn tools(&self) -> &Value {
        &self.tools
    }

    pub(super) fn offers(&self, name: &str) -> bool {
        self.tools.as_array().is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name))
    }

    pub(super) fn validate(&self, db: &Connection) -> Result<()> {
        ensure!(read_binding(db, self.lane, self.entry_id)? == self.binding, "open_chat_cancelled");
        Ok(())
    }

    pub(super) fn guard<T>(&self, effect: impl FnOnce() -> T) -> Result<T> {
        let db = self.store.db.locked();
        self.validate(&db)?;
        Ok(effect())
    }

    pub(super) fn save(&self, bot: &str, thread: &str) -> Result<()> {
        let state = Session {
            thread: thread.into(),
            fingerprint: self.fingerprint.clone(),
            binding: Binding { person: self.binding.person.clone(), cutoff: self.binding.cutoff },
        };
        ensure!(self.store.kv_set_if_bot(bot, &self.key, &serde_json::to_string(&state)?)?, "open_chat_cancelled");
        Ok(())
    }

    /// Registra a thread que aceitou a reinjeção nas entradas reinjetadas por inteiro (a truncada fica de fora):
    /// mensagem da pessoa em `deliveredThread`, resposta do agente em `thread`.
    pub(super) fn mark_injected(&self, items: &[(Option<String>, Value)], thread: &str) -> Result<()> {
        for (id, item) in items.iter().filter_map(|(id, item)| Some((id.as_ref()?, item))) {
            let field = if item["role"] == "user" { "deliveredThread" } else { "thread" };
            if let Some(entry) = self.store.entry(id) {
                let mut data = entry.data;
                data[field] = thread.into();
                self.store.update_entry(id, &data)?;
            }
        }
        Ok(())
    }

    pub(super) fn history(&self) -> Result<Vec<(Option<String>, Value)>> {
        let db = self.store.db.locked();
        self.validate(&db)?;
        let entries =
            crate::store::history_in_session_on(&db, &self.lane.chat, Some(self.lane.session_id()), i64::MAX, 200)?;
        let mut account_proof = db.prepare_cached(
            "SELECT COUNT(*) = 1 AND MAX(account_id) = ?5
             FROM donna_turn_usage WHERE bot_id=?1 AND chat_id=?2 AND session_id=?3 AND turn=?4",
        )?;
        let mut items = Vec::new();
        let mut remaining = 64 * 1024;
        for entry in entries.into_iter().rev().take_while(|entry| entry.seq >= self.binding.cutoff) {
            if entry.id == self.entry_id {
                continue;
            }
            let Some(text) = entry.data["text"].as_str().filter(|text| !text.is_empty()) else { continue };
            let (role, content) = match entry.kind.as_str() {
                "user"
                    if entry.data["status"] == "sent"
                        && entry.data["contentOrigin"].get("hubOrigin").is_none()
                        && profile::author(&entry).as_deref() == Some(&self.binding.person) =>
                {
                    ("user", "input_text")
                }
                "agent"
                    if entry.data["final"] == true
                        && entry.data["author"] == self.lane.chat
                        && profile::turn_is_person_on(&db, &entry, &self.binding.person)? =>
                {
                    ("assistant", "output_text")
                }
                _ => continue,
            };
            let same_account: Option<bool> = account_proof.query_row(
                params![self.lane.chat, self.lane.chat, self.lane.session_id(), entry.turn, self.account],
                |row| row.get(0),
            )?;
            if same_account != Some(true) {
                continue;
            }
            let complete = text.chars().count() <= 8192;
            let text = text.chars().take(8192).collect::<String>();
            let item = json!({"type":"message","role":role,"content":[{"type":content,"text":text}]});
            let size = serde_json::to_vec(&item)?.len() + 1;
            if size > remaining || items.len() == 40 {
                break;
            }
            remaining -= size;
            items.push((complete.then(|| entry.id.clone()), item));
        }
        items.reverse();
        Ok(items)
    }
}
