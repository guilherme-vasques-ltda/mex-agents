//! Conversation features on top of bots: messages to the user, reactions and quote replies, group room turns,
//! bot-to-bot requests, team management, prompt snapshots, long-term memory and automatic bot names.

pub mod context;
pub mod files;
pub(crate) mod fork_attachments;
pub mod group;
pub mod handoff;
pub mod manage;
pub mod memory;
pub mod naming;
pub mod oneshot;
pub mod outbox;
pub mod profile;
pub mod prompt;
pub mod reactions;
pub mod replies;
pub mod team;
pub mod uploads;
