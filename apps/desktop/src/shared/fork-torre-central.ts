// Central do Berga (docs/features/mission-board.md): o que o app lê do campo `central` da projeção `donnaControlTower`
// (tarefas, histórico e sessões abertas do Space) e como a tela agrupa. Só leitura: autoria e audiência são do Hub.
import type { TaskComment } from './fork-tarefas.ts'

export type CentralTaskState = 'backlog' | 'in_progress' | 'review' | 'done' | 'blocked' | 'cancelled'
export type CentralPriority = 'low' | 'normal' | 'high' | 'urgent'
export type CentralPlace = 'computer' | 'cloud'
export type CentralAuthor = { kind: 'owner' } | { kind: 'system' } | { kind: 'bot'; botId: string | null }

export interface CentralTask {
  projectId: string
  projectName: string
  taskId: string
  parentTaskId: string | null
  title: string
  description: string
  state: CentralTaskState
  assigneeBotId: string | null
  priority: CentralPriority | null
  dueAt: number | null
  touchedAt: number | null
  sessionIds: string[]
  /** Código curto só da tela (letras do Projeto + posição na ordem do Projeto); o Hub não o conhece. */
  code: string
}

export interface CentralActivity { projectId: string; taskId: string | null; at: number; author: CentralAuthor; action: string; summary: string }

export interface CentralSession {
  sessionId: string
  botId: string
  conversationId: string
  title: string
  principal: boolean
  parentSessionId: string | null
  depth: number
  createdAt: number
  lastUsedAt: number
  place: CentralPlace
}

export interface Central {
  tasks: CentralTask[]
  tasksOmitted: number
  activity: CentralActivity[]
  activityOmitted: number
  sessions: CentralSession[]
  sessionsOmitted: number
}

const STATES = new Set<CentralTaskState>(['backlog', 'in_progress', 'review', 'done', 'blocked', 'cancelled'])
const PRIORITIES = new Set<CentralPriority>(['low', 'normal', 'high', 'urgent'])
const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v)
const str = (v: unknown) => (typeof v === 'string' ? v : null)
const num = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) ? v : null)
const optStr = (v: unknown): string | null | undefined => (v == null ? null : typeof v === 'string' ? v : undefined)
const optNum = (v: unknown): number | null | undefined => (v == null ? null : num(v) ?? undefined)

/** Prefixo do código curto: as três primeiras letras do nome do Projeto; sem letras, `TAR`. */
export function codePrefix(projectName: string): string {
  const letters = [...projectName.normalize('NFD').replace(/\p{M}/gu, '')].filter((c) => /\p{L}/u.test(c)).slice(0, 3).join('')
  return letters ? letters.toLocaleUpperCase('en') : 'TAR'
}

function task(v: unknown): Omit<CentralTask, 'code'> | null {
  if (!isObj(v)) return null
  const projectId = str(v.projectId), projectName = str(v.projectName), taskId = str(v.taskId), title = str(v.title)
  const description = str(v.description)
  const parentTaskId = optStr(v.parentTaskId), assigneeBotId = optStr(v.assigneeBotId)
  const dueAt = optNum(v.dueAt), touchedAt = optNum(v.touchedAt)
  const state = v.state as CentralTaskState
  const priority = v.priority == null ? null : PRIORITIES.has(v.priority as CentralPriority) ? v.priority as CentralPriority : undefined
  const sessionIds = Array.isArray(v.sessionIds) && v.sessionIds.every((s) => typeof s === 'string') ? v.sessionIds as string[] : null
  if (!projectId || projectName === null || !taskId || title === null || description === null || !STATES.has(state) || priority === undefined
    || parentTaskId === undefined || assigneeBotId === undefined || dueAt === undefined || touchedAt === undefined || !sessionIds) return null
  return { projectId, projectName, taskId, parentTaskId, title, description, state, assigneeBotId, priority, dueAt, touchedAt, sessionIds }
}

function author(v: unknown): CentralAuthor | null {
  if (!isObj(v)) return null
  if (v.kind === 'owner' || v.kind === 'system') return { kind: v.kind }
  if (v.kind !== 'bot') return null
  const botId = optStr(v.botId)
  return botId === undefined ? null : { kind: 'bot', botId }
}

function activity(v: unknown): CentralActivity | null {
  if (!isObj(v)) return null
  const projectId = str(v.projectId), taskId = optStr(v.taskId), at = num(v.at), who = author(v.author)
  const action = str(v.action), summary = str(v.summary)
  if (!projectId || taskId === undefined || at === null || !who || action === null || summary === null) return null
  return { projectId, taskId, at, author: who, action, summary }
}

function session(v: unknown): CentralSession | null {
  if (!isObj(v)) return null
  const sessionId = str(v.sessionId), botId = str(v.botId), conversationId = str(v.conversationId), title = str(v.title)
  const parentSessionId = optStr(v.parentSessionId), depth = num(v.depth), createdAt = num(v.createdAt), lastUsedAt = num(v.lastUsedAt)
  const place = v.place === 'computer' || v.place === 'cloud' ? v.place : null
  if (!sessionId || !botId || !conversationId || title === null || typeof v.principal !== 'boolean' || parentSessionId === undefined
    || depth === null || createdAt === null || lastUsedAt === null || !place) return null
  return { sessionId, botId, conversationId, title, principal: v.principal, parentSessionId, depth, createdAt, lastUsedAt, place }
}

function list<T>(v: unknown, item: (raw: unknown) => T | null): T[] | null {
  if (!Array.isArray(v)) return null
  const out: T[] = []
  for (const raw of v) {
    const parsed = item(raw)
    if (!parsed) return null
    out.push(parsed)
  }
  return out
}

/** Um item que o app não entende torna a Central indisponível (nunca uma lista parcial que pareça completa). */
export function parseCentral(v: unknown): Central | null {
  if (!isObj(v)) return null
  const raw = list(v.tasks, task), activities = list(v.activity, activity), sessions = list(v.sessions, session)
  const tasksOmitted = num(v.tasksOmitted), activityOmitted = num(v.activityOmitted), sessionsOmitted = num(v.sessionsOmitted)
  if (!raw || !activities || !sessions || tasksOmitted === null || activityOmitted === null || sessionsOmitted === null) return null
  const position = new Map<string, number>()
  const tasks = raw.map((t) => {
    const n = (position.get(t.projectId) ?? 0) + 1
    position.set(t.projectId, n)
    return { ...t, code: `${codePrefix(t.projectName)}-${n}` }
  })
  return { tasks, tasksOmitted, activity: activities, activityOmitted, sessions, sessionsOmitted }
}

// MARK: apresentação

/** Os grupos da lista de tarefas, na ordem da tela; canceladas ficam de fora. */
export type TaskGroup = 'review' | 'in_progress' | 'blocked' | 'backlog' | 'done'
export const TASK_GROUPS: readonly TaskGroup[] = ['review', 'in_progress', 'blocked', 'backlog', 'done']

export function groupTasks(tasks: readonly CentralTask[]): { group: TaskGroup; tasks: CentralTask[] }[] {
  return TASK_GROUPS.map((group) => ({
    group,
    tasks: tasks.filter((t) => t.state === group).sort((a, b) => (b.touchedAt ?? 0) - (a.touchedAt ?? 0)),
  }))
}

/** Tarefas que ainda pedem trabalho (nem feitas nem canceladas). */
export const openTaskCount = (tasks: readonly CentralTask[]) => tasks.filter((t) => t.state !== 'done' && t.state !== 'cancelled').length

/** Threads: sessões sem sessão-mãe. Subagentes: sessões abertas por outra sessão. */
export const threadsOf = (sessions: readonly CentralSession[]) => sessions.filter((s) => s.parentSessionId === null)
export const subagentsOf = (sessions: readonly CentralSession[]) => sessions.filter((s) => s.parentSessionId !== null)

/** As tarefas de uma thread: as ligadas a ela pelo Hub; sem ligação, as abertas do mesmo bot. */
export function tasksOfThread(thread: CentralSession, tasks: readonly CentralTask[]): CentralTask[] {
  const linked = tasks.filter((t) => t.sessionIds.includes(thread.sessionId))
  if (linked.length || !thread.principal) return linked
  return tasks.filter((t) => t.assigneeBotId === thread.botId && t.state !== 'done' && t.state !== 'cancelled')
}

/** As sessões abertas a partir desta (filhas diretas). */
export const childrenOf = (session: CentralSession, sessions: readonly CentralSession[]) => sessions.filter((s) => s.parentSessionId === session.sessionId)

/** O histórico de uma tarefa, como o Hub mandou. */
export const activityOf = (task: CentralTask, activity: readonly CentralActivity[]) =>
  activity.filter((a) => a.projectId === task.projectId && a.taskId === task.taskId)

export type FeedItem =
  | { kind: 'updates'; at: number; items: CentralActivity[]; bots: string[]; owner: boolean }
  | { kind: 'comment'; at: number; comment: TaskComment }

/**
 * O feed da tarefa: comentários como posts e, entre eles, as mudanças seguidas agrupadas numa linha
 * ("Berga, Pesquisa e mais 1 fizeram 6 atualizações"), do mais antigo para o mais novo.
 */
export function feedOf(activity: readonly CentralActivity[], comments: readonly TaskComment[]): FeedItem[] {
  const merged = [
    ...activity.map((a) => ({ at: a.at, a })),
    ...comments.map((c) => ({ at: c.at, c })),
  ].sort((x, y) => x.at - y.at)
  const out: FeedItem[] = []
  for (const m of merged) {
    if ('c' in m) {
      out.push({ kind: 'comment', at: m.at, comment: m.c })
      continue
    }
    const last = out.at(-1)
    const group = last?.kind === 'updates' ? last : null
    const target = group ?? { kind: 'updates' as const, at: m.at, items: [], bots: [], owner: false }
    target.items.push(m.a)
    target.at = m.at
    if (m.a.author.kind === 'bot' && m.a.author.botId && !target.bots.includes(m.a.author.botId)) target.bots.push(m.a.author.botId)
    if (m.a.author.kind === 'owner') target.owner = true
    if (!group) out.push(target)
  }
  return out
}

/** Unidade e valor do "há quanto tempo", para a tela formatar no idioma. */
export function ago(at: number, now: number): { unit: 'agora' | 'm' | 'h' | 'd'; n: number } {
  const min = Math.floor(Math.max(0, now - at) / 60_000)
  if (min < 1) return { unit: 'agora', n: 0 }
  if (min < 60) return { unit: 'm', n: min }
  if (min < 48 * 60) return { unit: 'h', n: Math.floor(min / 60) }
  return { unit: 'd', n: Math.floor(min / 1440) }
}
