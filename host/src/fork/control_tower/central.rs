//! Central do Berga: tarefas, histórico e sessões do Space autorizado, lidos na Connection já aberta pela Torre.
use super::projection::Conversation;
use crate::fork::{
    projetos::{
        model::{Priority, Project, ProjectState, Task, TaskMeta, TaskState},
        store::task_meta,
    },
    sessoes::{runs_on::Place, store as sessions},
};
use anyhow::Result;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const TASKS: usize = 500;
const ACTIVITY: usize = 300;
const SESSIONS: usize = 200;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Central {
    /// Na ordem de cada Projeto (Projetos por id); o código curto da tela sai dessa ordem.
    pub tasks: Vec<CentralTask>,
    pub tasks_omitted: usize,
    pub activity: Vec<Activity>,
    pub activity_omitted: usize,
    pub sessions: Vec<CentralSession>,
    pub sessions_omitted: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CentralTask {
    pub project_id: String,
    pub project_name: String,
    pub task_id: String,
    pub parent_task_id: Option<String>,
    pub title: String,
    pub description: String,
    pub state: TaskState,
    /// Só um bot do roster deste Space; responsável de fora vira `null`.
    pub assignee_bot_id: Option<String>,
    pub priority: Option<Priority>,
    pub due_at: Option<i64>,
    pub touched_at: Option<i64>,
    /// Sessões da tarefa que também estão em `sessions` desta coleta.
    pub session_ids: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Activity {
    pub project_id: String,
    pub task_id: Option<String>,
    pub at: i64,
    pub author: Author,
    pub action: String,
    pub summary: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Author {
    Owner,
    System,
    /// Bot fora do roster deste Space aparece sem identificador.
    #[serde(rename_all = "camelCase")]
    Bot {
        bot_id: Option<String>,
    },
}

/// Sessão aberta de uma conversa autorizada; o lugar sai só como tipo, nunca o identificador do cadastro.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CentralSession {
    pub session_id: String,
    pub bot_id: String,
    pub conversation_id: String,
    pub title: String,
    pub principal: bool,
    pub parent_session_id: Option<String>,
    pub depth: i64,
    pub created_at: i64,
    pub last_used_at: i64,
    pub place: Place,
}

#[derive(Deserialize)]
struct Entry {
    at: i64,
    author: String,
    action: String,
    #[serde(rename = "taskId")]
    task_id: Option<String>,
    summary: String,
}

pub(super) fn project(
    c: &Connection,
    hub: &str,
    space: &str,
    roster: &[&str],
    conversations: &[Conversation],
) -> Result<Central> {
    let sessions = open_sessions(c, roster, conversations);
    let sessions_omitted = sessions.len().saturating_sub(SESSIONS);
    let sessions: Vec<CentralSession> = sessions.into_iter().take(SESSIONS).collect();

    let mut projects = HashSet::new();
    let mut tasks = Vec::new();
    let rows = c
        .prepare("SELECT id,project,tasks FROM donna_projects WHERE hub_id=?1 AND space_id=?2 ORDER BY id")?
        .query_map(params![hub, space], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, project, list) in rows {
        let project: Project = serde_json::from_str(&project)?;
        anyhow::ensure!(project.id == id, "projects_invalid");
        if project.state == ProjectState::Archived {
            continue;
        }
        let meta = task_meta(c, hub, space, &id)?;
        let links = task_sessions(c, hub, space, &id)?;
        for task in serde_json::from_str::<Vec<Task>>(&list)? {
            let meta: Option<TaskMeta> = meta.get(&task.id).map(|m| serde_json::from_value(m.clone())).transpose()?;
            let session_ids = links
                .iter()
                .filter(|(t, s)| *t == task.id && sessions.iter().any(|x| x.session_id == *s))
                .map(|(_, s)| s.clone())
                .collect();
            tasks.push(CentralTask {
                project_id: id.clone(),
                project_name: project.name.clone(),
                task_id: task.id,
                parent_task_id: task.parent_task_id,
                title: task.title,
                description: task.description,
                state: task.state,
                assignee_bot_id: task.assignee_bot_id.filter(|b| roster.contains(&b.as_str())),
                priority: meta.as_ref().and_then(|m| m.priority),
                due_at: meta.as_ref().and_then(|m| m.due_at),
                touched_at: None,
                session_ids,
            });
        }
        projects.insert(id);
    }

    let mut touched: HashMap<(String, String), i64> = HashMap::new();
    let mut activity = Vec::new();
    let mut activity_total = 0usize;
    let mut st = c.prepare(
        "SELECT project_id,entry FROM donna_project_history WHERE hub_id=?1 AND space_id=?2 ORDER BY seq DESC",
    )?;
    let mut rows = st.query(params![hub, space])?;
    while let Some(row) = rows.next()? {
        let project: String = row.get(0)?;
        if !projects.contains(&project) {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Entry>(&row.get::<_, String>(1)?) else { continue };
        if let Some(task) = &entry.task_id {
            let at = touched.entry((project.clone(), task.clone())).or_insert(entry.at);
            *at = (*at).max(entry.at);
        }
        activity_total += 1;
        if activity.len() < ACTIVITY {
            let author = match entry.author.as_str() {
                "owner" => Author::Owner,
                "system" => Author::System,
                other => match other.strip_prefix("bot:") {
                    Some(bot) => Author::Bot { bot_id: roster.contains(&bot).then(|| bot.to_owned()) },
                    None => Author::System,
                },
            };
            activity.push(Activity {
                project_id: project,
                task_id: entry.task_id,
                at: entry.at,
                author,
                action: entry.action,
                summary: entry.summary,
            });
        }
    }
    for task in &mut tasks {
        task.touched_at = touched.get(&(task.project_id.clone(), task.task_id.clone())).copied();
    }
    let tasks_omitted = tasks.len().saturating_sub(TASKS);
    tasks.truncate(TASKS);
    Ok(Central {
        tasks,
        tasks_omitted,
        activity_omitted: activity_total - activity.len(),
        activity,
        sessions,
        sessions_omitted,
    })
}

fn task_sessions(c: &Connection, hub: &str, space: &str, project: &str) -> Result<Vec<(String, String)>> {
    Ok(c.prepare(
        "SELECT task_id,session_id FROM donna_task_sessions WHERE hub_id=?1 AND space_id=?2 AND project_id=?3",
    )?
    .query_map(params![hub, space, project], |r| Ok((r.get(0)?, r.get(1)?)))?
    .collect::<rusqlite::Result<_>>()?)
}

/// Uma conversa ilegível sai da lista sem derrubar as outras.
fn open_sessions(c: &Connection, roster: &[&str], conversations: &[Conversation]) -> Vec<CentralSession> {
    let mut result = Vec::new();
    for conversation in conversations.iter().filter(|c| !c.closed && roster.contains(&c.bot_id.as_str())) {
        let rows = match sessions::list(c, &conversation.id) {
            Ok(rows) => rows,
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "sessões de uma conversa indisponíveis na Central");
                continue;
            }
        };
        result.extend(rows.into_iter().filter(|s| s.state == "open").map(|s| CentralSession {
            place: s.runs_on.as_ref().map_or(Place::Computer, |r| r.kind),
            session_id: s.id,
            bot_id: conversation.bot_id.clone(),
            conversation_id: conversation.id.clone(),
            title: s.title,
            principal: s.principal,
            parent_session_id: s.parent_session,
            depth: s.depth,
            created_at: s.created_at,
            last_used_at: s.last_used_at,
        }));
    }
    result.sort_by(|a, b| b.last_used_at.cmp(&a.last_used_at).then_with(|| a.session_id.cmp(&b.session_id)));
    result
}
