// Modified from Codync v2.20.3 (Apache-2.0, github.com/leepokai/Codync); see MODIFICACOES.md.
//! What a user message asks the agent: the note on the message it replies to, its text with a
//! `/skill …` command expanded, then data prepared from the attachments.

use crate::chat::{replies, uploads};
use crate::hub::Hub;
use crate::store::{BotConfig, Store};
use serde_json::Value;
use std::path::Path;

/// `skills`: the asked bot's skills on. `root`: the chat's uploads (`uploads::root`; a group's
/// own in a group). `attachments`: the message's `{id, name}` upload metadata, as saved in the chat.
pub fn of_message(store: &Store, skills: &[String], root: &Path, text: &str, attachments: &[Value]) -> String {
    let asked = crate::market::expand_command(store, skills, text);
    let asked = asked.as_deref().unwrap_or(text);
    super::fork_attachments::append_prompt(root, asked, attachments)
}

/// What a user message in `bot`'s own chat (its saved `data`) asks the agent.
pub fn of_entry(hub: &Hub, bot: &BotConfig, data: &Value) -> String {
    let text = data["text"].as_str().unwrap_or_default();
    let attachments = data["attachments"].as_array().map_or(&[][..], Vec::as_slice);
    let asked = of_message(&hub.store, &bot.skills, &uploads::root(bot), text, attachments);
    match replies::note(
        hub,
        bot.context.as_ref().map_or(bot.id.as_str(), |c| c.conversation_id.as_str()),
        &data["replyTo"],
    ) {
        Some(note) => format!("{note}\n{asked}"),
        None => asked,
    }
}
