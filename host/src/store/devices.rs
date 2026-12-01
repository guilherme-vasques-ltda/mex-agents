// Modified from Codync v2.20.3 (Apache-2.0, github.com/leepokai/Codync); see MODIFICACOES.md.
//! Authorized devices and their push and Live Activity tickets.

use super::{Store, logged, now_ms};
use crate::LockExt;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where an authorized device came from (wire values `local` / `account`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeviceSource {
    /// Paired with the QR code shown on this computer.
    Local,
    /// Approved here for a signed-in account; kept alive by a lease the cloud renews.
    Account,
}

/// What a device may do (wire values `control` / `screen`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    Control,
    Screen,
    WebChat,
    Executor,
    #[serde(rename = "owner.devices")]
    OwnerDevices,
    A2Session,
}

/// One row of the authorized-device table (spec §4.3).
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub key: String,
    pub name: String,
    pub platform: String,
    pub source: DeviceSource,
    #[serde(skip)]
    pub grant_id: Option<String>,
    pub scopes: Vec<Scope>,
    pub lease_until: Option<i64>,
    pub created_at: i64,
    pub last_seen_at: Option<i64>,
}

impl Device {
    pub(crate) const WEB_PAREAMENTO_MS: i64 = 24 * 60 * 60 * 1000;

    pub(crate) fn concessao_web_valida(&self, agora: i64) -> bool {
        match self.platform.as_str() {
            "web" => {
                self.source == DeviceSource::Local
                    && self.grant_id.is_none()
                    && self.scopes == [Scope::WebChat]
                    && self.created_at <= agora
                    && self.lease_until.is_some_and(|prazo| {
                        prazo > agora && prazo <= self.created_at.saturating_add(Self::WEB_PAREAMENTO_MS)
                    })
            }
            _ => !self.scopes.contains(&Scope::WebChat),
        }
    }
}

/// A push ticket with the device's push key (§6.7) and account context.
pub struct PushTicket {
    pub ticket: String,
    /// O aparelho dono do ticket: o push escolhe o idioma das notificações por ele (MX-138).
    pub device_key: String,
    pub push_key: Option<String>,
    pub ctx: Option<String>,
}

const DEVICE_COLS: &str = "key, name, platform, source, grant_id, scopes, lease_until, created_at, last_seen_at";

fn row_device(r: &rusqlite::Row) -> rusqlite::Result<Device> {
    let source: String = r.get(3)?;
    let scopes: String = r.get(5)?;
    Ok(Device {
        key: r.get(0)?,
        name: r.get(1)?,
        platform: r.get(2)?,
        // Unknown values grant nothing: an unreadable source is an account device (leased),
        // unreadable scopes are none.
        source: serde_json::from_value(Value::String(source)).unwrap_or(DeviceSource::Account),
        grant_id: r.get(4)?,
        scopes: serde_json::from_str(&scopes).unwrap_or_default(),
        lease_until: r.get(6)?,
        created_at: r.get(7)?,
        last_seen_at: r.get(8)?,
    })
}

pub(crate) fn device_on(c: &rusqlite::Connection, key: &str) -> rusqlite::Result<Option<Device>> {
    c.query_row(&format!("SELECT {DEVICE_COLS} FROM devices WHERE key = ?1"), [key], row_device).optional()
}

impl Store {
    pub fn device(&self, key: &str) -> Option<Device> {
        let c = self.db.locked();
        logged("device", device_on(&c, key)).flatten()
    }

    pub fn devices(&self) -> Result<Vec<Device>> {
        let c = self.db.locked();
        let mut st = c.prepare(&format!("SELECT {DEVICE_COLS} FROM devices ORDER BY created_at"))?;
        Ok(st.query_map([], row_device)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Adds (or, for a key paired again, refreshes) an authorized device.
    pub fn put_device(&self, d: &Device) -> Result<()> {
        let mut c = self.db.locked();
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        put_device_on(&tx, d)?;
        tx.commit()?;
        Ok(())
    }

    /// Removes a device with its push and Live Activity tickets; false when it wasn't there.
    /// The Hub revokes through `Hub::revoke_device`, which also blocks the key.
    #[cfg(test)]
    pub fn remove_device(&self, key: &str) -> Result<bool> {
        let mut c = self.db.locked();
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let removed = remove_device_on(&tx, key)?;
        tx.commit()?;
        Ok(removed)
    }

    /// Extends an account device's lease (the cloud still lists its grant).
    pub fn renew_account_lease(&self, key: &str, grant: &str, until: i64) -> Result<()> {
        let c = self.db.locked();
        c.execute(
            "UPDATE devices SET lease_until = ?3 WHERE key = ?1 AND grant_id = ?2 AND source = 'account'",
            params![key, grant, until],
        )?;
        Ok(())
    }

    #[cfg(test)]
    pub fn set_lease(&self, key: &str, until: i64) -> Result<()> {
        let c = self.db.locked();
        c.execute("UPDATE devices SET lease_until = ?2 WHERE key = ?1", params![key, until])?;
        Ok(())
    }

    pub fn touch_device(&self, key: &str) -> Result<()> {
        let c = self.db.locked();
        c.execute("UPDATE devices SET last_seen_at = ?2 WHERE key = ?1", params![key, now_ms()])?;
        Ok(())
    }

    #[cfg(test)]
    pub fn add_push_ticket(
        &self,
        ticket: &str,
        device_key: &str,
        push_key: Option<&str>,
        ctx: Option<&str>,
        name: &str,
    ) -> Result<()> {
        let mut c = self.db.locked();
        let tx = c.transaction()?;
        Self::add_push_ticket_on(&tx, ticket, device_key, push_key, ctx, name)?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn add_push_ticket_on(
        c: &rusqlite::Connection,
        ticket: &str,
        device_key: &str,
        push_key: Option<&str>,
        ctx: Option<&str>,
        name: &str,
    ) -> Result<()> {
        // Relay tickets use a random nonce; registering again must replace this device's old ticket.
        Self::remove_push_tickets_on(c, device_key)?;
        c.execute(
            "INSERT INTO push_tickets(ticket, device_key, push_key, ctx, name, created_at) VALUES(?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(ticket) DO UPDATE SET device_key = ?2, push_key = ?3, ctx = ?4, name = ?5",
            params![ticket, device_key, push_key, ctx, name, now_ms()],
        )?;
        Ok(())
    }

    /// Stops alerts to a device (its notification switch is off); Live Activity tickets stay.
    pub(crate) fn remove_push_tickets_on(c: &rusqlite::Connection, device_key: &str) -> Result<()> {
        c.execute("DELETE FROM push_tickets WHERE device_key = ?1", [device_key])?;
        Ok(())
    }

    pub fn remove_push_ticket(&self, ticket: &str) -> Result<()> {
        let c = self.db.locked();
        // If the newest ticket for an identity is dead or superseded, do not fall back
        // to its older rows on the next delivery. A concurrently replaced ticket is untouched.
        c.execute(
            "DELETE FROM push_tickets WHERE device_key = (SELECT device_key FROM push_tickets WHERE ticket = ?1)
             AND rowid <= (SELECT rowid FROM push_tickets WHERE ticket = ?1)",
            [ticket],
        )?;
        c.execute("DELETE FROM activity_tickets WHERE ticket = ?1", [ticket])?;
        Ok(())
    }

    pub fn push_tickets(&self) -> Vec<PushTicket> {
        let c = self.db.locked();
        let rows = c.prepare("SELECT ticket, device_key, push_key, ctx FROM push_tickets WHERE rowid IN (SELECT MAX(rowid) FROM push_tickets GROUP BY device_key) ORDER BY rowid").and_then(|mut st| {
            st.query_map([], |r| {
                Ok(PushTicket { ticket: r.get(0)?, device_key: r.get(1)?, push_key: r.get(2)?, ctx: r.get(3)? })
            })?
                .collect::<rusqlite::Result<Vec<_>>>()
        });
        logged("push tickets", rows).unwrap_or_default()
    }

    #[cfg(test)]
    pub fn add_activity_ticket(&self, ticket: &str, bot_id: &str, device_key: &str) -> Result<()> {
        let mut c = self.db.locked();
        let tx = c.transaction()?;
        Self::add_activity_ticket_on(&tx, ticket, bot_id, device_key)?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn add_activity_ticket_on(
        c: &rusqlite::Connection,
        ticket: &str,
        bot_id: &str,
        device_key: &str,
    ) -> Result<()> {
        Self::remove_activity_ticket_on(c, bot_id, device_key)?;
        c.execute(
            "INSERT INTO activity_tickets(ticket, bot_id, device_key, created_at) VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(ticket) DO UPDATE SET bot_id = ?2, device_key = ?3",
            params![ticket, bot_id, device_key, now_ms()],
        )?;
        Ok(())
    }

    pub fn activity_tickets(&self, bot_id: &str) -> Vec<String> {
        let c = self.db.locked();
        let rows = c
            .prepare("SELECT ticket FROM activity_tickets WHERE bot_id = ?1 AND rowid IN (SELECT MAX(rowid) FROM activity_tickets GROUP BY bot_id, device_key)")
            .and_then(|mut st| st.query_map([bot_id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>());
        logged("activity tickets", rows).unwrap_or_default()
    }

    #[cfg(test)]
    pub fn remove_activity_ticket(&self, bot_id: &str, device_key: &str) -> Result<()> {
        Self::remove_activity_ticket_on(&self.db.locked(), bot_id, device_key)
    }

    pub(crate) fn remove_activity_ticket_on(c: &rusqlite::Connection, bot_id: &str, device_key: &str) -> Result<()> {
        c.execute("DELETE FROM activity_tickets WHERE bot_id = ?1 AND device_key = ?2", params![bot_id, device_key])?;
        Ok(())
    }

    /// Forgets a bot's Live Activity tickets (its activity ended); returns them.
    pub fn take_activity_tickets(&self, bot_id: &str) -> Vec<String> {
        let tickets = self.activity_tickets(bot_id);
        if let Err(error) = self.db.locked().execute("DELETE FROM activity_tickets WHERE bot_id = ?1", [bot_id]) {
            tracing::warn!(%error, bot = bot_id, "couldn't forget Live Activity tickets");
        }
        tickets
    }
}

/// Grava (ou, para uma chave pareada de novo, atualiza) o aparelho na Tx do chamador.
pub(crate) fn put_device_on(c: &rusqlite::Connection, d: &Device) -> Result<()> {
    let restricted = d.scopes.contains(&Scope::A2Session);
    anyhow::ensure!(
        !restricted || d.source == DeviceSource::Account && d.scopes == [Scope::A2Session] && d.grant_id.is_some(),
        "invalid A2 session grant"
    );
    if let Some(previous) = device_on(c, &d.key)?
        && (restricted || previous.scopes.contains(&Scope::A2Session))
    {
        anyhow::ensure!(
            previous.source == d.source && previous.scopes == d.scopes && previous.grant_id == d.grant_id,
            "revoke the existing device grant before changing A2 authority"
        );
    }
    c.execute(
        "INSERT INTO devices(key, name, platform, source, grant_id, scopes, lease_until, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(key) DO UPDATE SET name = ?2, platform = ?3, source = ?4, grant_id = ?5,
           scopes = ?6, lease_until = ?7, created_at = CASE WHEN excluded.platform = 'web' THEN excluded.created_at ELSE devices.created_at END",
        params![
            d.key,
            d.name,
            d.platform,
            serde_json::to_value(d.source)?.as_str(),
            d.grant_id,
            serde_json::to_string(&d.scopes)?,
            d.lease_until,
            d.created_at
        ],
    )?;
    Ok(())
}

/// `remove_device` inside the caller's transaction.
pub(crate) fn remove_device_on(c: &rusqlite::Connection, key: &str) -> Result<bool> {
    let n = c.execute("DELETE FROM devices WHERE key = ?1", [key])?;
    c.execute("DELETE FROM push_tickets WHERE device_key = ?1", [key])?;
    c.execute("DELETE FROM activity_tickets WHERE device_key = ?1", [key])?;
    c.execute("DELETE FROM kv WHERE k = ?1", [format!("{}{key}", crate::fork::idioma_app::APARELHO)])?;
    Ok(n > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::temp_store;

    #[test]
    fn removing_a_device_drops_its_tickets() {
        let s = temp_store();
        let d = Device {
            key: "dk1".into(),
            name: "Phone".into(),
            platform: "ios".into(),
            source: DeviceSource::Local,
            grant_id: None,
            scopes: vec![Scope::Control, Scope::Screen],
            lease_until: None,
            created_at: 1,
            last_seen_at: None,
        };
        s.put_device(&d).unwrap();
        s.put_device(&Device { key: "dk2".into(), ..d.clone() }).unwrap();
        s.add_push_ticket("t1", "dk1", Some("pk"), Some("local"), "Phone").unwrap();
        s.add_push_ticket("t2", "dk2", None, None, "Phone").unwrap();
        s.add_activity_ticket("a1", "b1", "dk1").unwrap();
        s.add_activity_ticket("a2", "b1", "dk2").unwrap();
        let got = s.device("dk1").unwrap();
        assert_eq!((got.source, got.scopes), (DeviceSource::Local, vec![Scope::Control, Scope::Screen]));

        assert!(s.remove_device("dk1").unwrap());
        assert!(!s.remove_device("dk1").unwrap());
        assert!(s.device("dk1").is_none());
        assert_eq!(s.push_tickets().iter().map(|t| t.ticket.as_str()).collect::<Vec<_>>(), ["t2"]);
        assert_eq!(s.activity_tickets("b1"), ["a2"]);
        assert_eq!(s.take_activity_tickets("b1"), ["a2"]);
        assert_eq!(s.activity_tickets("b1").len(), 0);
    }

    #[test]
    fn only_latest_ticket_is_used_before_an_existing_phone_reregisters() {
        let s = temp_store();
        s.db.locked().execute_batch(
            "INSERT INTO push_tickets(ticket, device_key, created_at) VALUES('old', 'phone', 1), ('new', 'phone', 2), ('other', 'phone2', 3);
             INSERT INTO activity_tickets(ticket, bot_id, device_key, created_at) VALUES('old-a', 'bot', 'phone', 1), ('new-a', 'bot', 'phone', 2);"
        ).unwrap();
        let tickets = s.push_tickets();
        assert_eq!(tickets.len(), 2);
        assert!(!tickets.iter().any(|ticket| ticket.ticket == "old"));
        assert_eq!(s.activity_tickets("bot"), ["new-a"]);
        s.remove_push_ticket("new").unwrap();
        assert_eq!(s.push_tickets().iter().map(|ticket| ticket.ticket.as_str()).collect::<Vec<_>>(), ["other"]);
    }

    #[test]
    fn ending_one_phone_activity_preserves_other_bots_and_phones() {
        let s = temp_store();
        s.add_activity_ticket("one", "bot", "phone").unwrap();
        s.add_activity_ticket("two", "bot", "other-phone").unwrap();
        s.add_activity_ticket("three", "other-bot", "phone").unwrap();
        s.remove_activity_ticket("bot", "phone").unwrap();
        assert_eq!(s.activity_tickets("bot"), ["two"]);
        assert_eq!(s.activity_tickets("other-bot"), ["three"]);
        s.remove_activity_ticket("bot", "phone").unwrap();
        assert_eq!(s.activity_tickets("bot"), ["two"]);
    }

    #[test]
    fn registration_replaces_old_keys_and_activity_tokens_for_one_device_only() {
        let s = temp_store();
        s.add_push_ticket("old", "phone", None, Some("local"), "Phone").unwrap();
        s.add_push_ticket("other", "other-phone", Some("other-key"), Some("local"), "Other").unwrap();
        s.add_push_ticket("new", "phone", Some("new-key"), Some("local"), "Phone").unwrap();
        let tickets = s.push_tickets();
        assert_eq!(tickets.len(), 2);
        assert!(!tickets.iter().any(|t| t.ticket == "old"));
        assert_eq!(tickets.iter().find(|t| t.ticket == "new").unwrap().push_key.as_deref(), Some("new-key"));
        s.add_activity_ticket("old-activity", "bot", "phone").unwrap();
        s.add_activity_ticket("new-activity", "bot", "phone").unwrap();
        s.add_activity_ticket("other-bot", "bot2", "phone").unwrap();
        assert_eq!(s.activity_tickets("bot"), ["new-activity"]);
        s.remove_push_ticket("new-activity").unwrap();
        assert_eq!(s.activity_tickets("bot").len(), 0);
        assert_eq!(s.activity_tickets("bot2"), ["other-bot"]);
    }
}
