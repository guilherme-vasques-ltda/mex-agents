// Central do Berga (docs/features/mission-board.md): barra de seções e blocos de tarefas, threads e subagentes, no
// formato de lista do Linear. Só desenha o campo `central` da fotografia do Hub e envia intenções de navegação.
import type { ReactNode } from 'react'
import {
  ago, groupTasks, openTaskCount, subagentsOf, tasksOfThread, threadsOf, type Central, type CentralSession, type CentralTask,
} from '@shared/fork-torre-central'
import type { Observation, TowerBot } from '@shared/fork-torre'
import { isolado } from '@shared/bidi'
import { localeDe } from '../../../lib/fork-i18n/index.ts'
import { useIdioma, useT, type Tradutor } from '../../../lib/fork-i18n/estado'
import { Icon } from '../../../components/Icon'
import { columnName } from '../projetos/ProjetosView'
import { PriorityMark, StateDot } from '../projetos/TarefasView'
import './central.css'

export type CentralView = 'all' | 'need' | 'tasks' | 'threads' | 'subs'
const VIEWS: readonly CentralView[] = ['all', 'need', 'tasks', 'threads', 'subs']
const NAV_ICON: Record<CentralView, string> = { all: 'square.grid.2x2', need: 'exclamationmark.circle', tasks: 'list.bullet.rectangle', threads: 'bubble.left.and.bubble.right', subs: 'arrow.triangle.branch' }

export function CentralNav({ view, onView, counts, place }: {
  view: CentralView
  onView: (v: CentralView) => void
  counts: Record<CentralView, number | null>
  place: string
}) {
  const t = useT()
  const idioma = useIdioma()
  return (
    <nav className="central-side" aria-label={t('torre.central.navegacao')}>
      <p className="central-side-place"><bdi>{place}</bdi></p>
      {VIEWS.map((v) => {
        const n = counts[v]
        return (
          <button key={v} className="central-nav" data-view={v} aria-current={view === v ? 'page' : undefined} onClick={() => onView(v)}>
            <Icon name={NAV_ICON[v]} size={13} />
            <span>{t(`torre.central.vista.${v}`)}</span>
            {n ? <span className={`central-nav-n${v === 'need' ? ' is-hot' : ''}`}>{n.toLocaleString(localeDe(idioma))}</span> : null}
          </button>
        )
      })}
    </nav>
  )
}

export function centralCounts(central: Central | null, need: number | null): Record<CentralView, number | null> {
  return {
    all: null,
    need,
    tasks: central ? openTaskCount(central.tasks) : null,
    threads: central ? threadsOf(central.sessions).length : null,
    subs: central ? subagentsOf(central.sessions).length : null,
  }
}

function since(t: Tradutor, at: number | null, now: number) {
  if (at === null) return null
  const a = ago(at, now)
  return a.unit === 'agora' ? t('torre.central.agora') : t(`torre.central.ha.${a.unit}`, { n: String(a.n) })
}

function Group({ id, title, count, children }: { id: string; title: string; count: number; children: ReactNode }) {
  const t = useT()
  const idioma = useIdioma()
  return (
    <details className="central-group" data-group={id} open={id !== 'done'}>
      <summary className="central-group-head"><Icon name="chevron.down" size={10} /> {title} <span>{count.toLocaleString(localeDe(idioma))}</span></summary>
      <div className="central-rows">{count ? children : <p className="central-empty">{t('torre.central.vazio.grupo')}</p>}</div>
    </details>
  )
}

export interface CentralBlocksProps {
  view: Exclude<CentralView, 'need'>
  central: Observation<Central>
  bots: readonly TowerBot[]
  now: number
  face: (bot: TowerBot, size: number) => ReactNode
  onOpenTask: ((task: CentralTask) => void) | null
  goTo: (conversationId: string, botId: string) => (() => void) | null
}

/** Os blocos da Central abaixo de "Precisa de você": tarefas por estado, threads e subagentes. */
export function CentralBlocks(p: CentralBlocksProps) {
  const t = useT()
  if (p.central.availability !== 'available') return <p className="central-note" role="status"><Icon name="info.circle" size={13} /> {t('torre.central.indisponivel')}</p>
  const c = p.central.value
  const show = (v: CentralView) => (p.view === 'all' ? v === 'tasks' : p.view === v)
  return (
    <>
      {show('tasks') ? <Tasks {...p} central={c} /> : null}
      {show('threads') ? <Threads {...p} central={c} /> : null}
      {show('subs') ? <Subagents {...p} central={c} /> : null}
    </>
  )
}

type Inner = Omit<CentralBlocksProps, 'central'> & { central: Central }

const botName = (bots: readonly TowerBot[], id: string | null) => (id ? bots.find((b) => b.botId === id) ?? null : null)

function Omitted({ n }: { n: number }) {
  const t = useT()
  const idioma = useIdioma()
  return n > 0 ? <p className="central-more">{t('torre.central.omitidos', { n: n.toLocaleString(localeDe(idioma)) })}</p> : null
}

function Tasks({ central, bots, now, face, onOpenTask, view }: Inner) {
  const t = useT()
  if (!central.tasks.length) return view === 'tasks' ? <p className="central-empty">{t('torre.central.vazio.tarefas')}</p> : null
  const threads = new Map(central.sessions.map((s) => [s.sessionId, s]))
  return (
    <>
      {groupTasks(central.tasks).filter((g) => g.tasks.length || g.group !== 'blocked').map(({ group, tasks }) => (
        <Group key={group} id={group} title={columnName(t, group)} count={tasks.length}>
          {tasks.map((task) => {
            const bot = botName(bots, task.assigneeBotId)
            const thread = task.sessionIds.map((id) => threads.get(id)).find(Boolean)
            const open = onOpenTask ? () => onOpenTask(task) : null
            return (
              <button key={`${task.projectId}:${task.taskId}`} className="central-row" data-task={task.code} disabled={!open}
                aria-label={t('torre.central.abrirTarefa', { codigo: task.code, titulo: isolado(task.title) })} onClick={() => open?.()}>
                <StateDot state={task.state} />
                <span className="central-row-title" dir="auto">{task.title}</span>
                <span className="central-row-sub">
                  <span className="central-code">{task.code}</span>
                  {bot ? <> · {face(bot, 16)} <bdi>{bot.name}</bdi></> : <> · {t('torre.central.semResponsavel')}</>}
                  {thread ? <> · <Icon name="bubble.left" size={11} /> <bdi>{threadTitle(t, thread, bots)}</bdi></> : null}
                </span>
                <span className="central-row-end"><PriorityMark priority={task.priority} /> {since(t, task.touchedAt, now)}</span>
              </button>
            )
          })}
        </Group>
      ))}
      <Omitted n={central.tasksOmitted} />
    </>
  )
}

function threadTitle(t: Tradutor, s: CentralSession, bots: readonly TowerBot[]) {
  return s.title || (s.principal ? t('torre.central.threadPrincipal') : botName(bots, s.botId)?.name ?? t('torre.central.thread'))
}

function Threads({ central, bots, now, face, goTo, view }: Inner) {
  const t = useT()
  const list = threadsOf(central.sessions)
  if (!list.length && view === 'all') return null
  const subs = subagentsOf(central.sessions)
  return (
    <Group id="threads" title={t('torre.central.vista.threads')} count={list.length}>
      {list.map((s) => {
        const bot = botName(bots, s.botId)
        const tasks = tasksOfThread(s, central.tasks)
        const children = subs.filter((x) => x.parentSessionId === s.sessionId).length
        const open = goTo(s.conversationId, s.botId)
        return (
          <button key={s.sessionId} className="central-row" data-thread={s.sessionId} disabled={!open} onClick={() => open?.()}
            aria-label={t('torre.central.abrirThread', { nome: isolado(bot?.name ?? '') })}>
            <Icon name={s.place === 'cloud' ? 'cloud' : 'desktopcomputer'} size={13} />
            <span className="central-row-title" dir="auto">{threadTitle(t, s, bots)}</span>
            <span className="central-row-sub">
              {bot ? <>{face(bot, 16)} <bdi>{bot.name}</bdi> · </> : null}{t(`torre.central.lugar.${s.place}`)}
              {tasks.length ? <> · {t('torre.central.tarefasDaThread', { lista: tasks.map((x) => x.code).join(', ') })}</> : null}
              {children ? <> · {t('torre.central.subagentesDaThread', { n: String(children) })}</> : null}
            </span>
            <span className="central-row-end">{since(t, s.lastUsedAt, now)}</span>
          </button>
        )
      })}
      <Omitted n={view === 'threads' ? central.sessionsOmitted : 0} />
    </Group>
  )
}

function Subagents({ central, bots, now, goTo, view }: Inner) {
  const t = useT()
  const list = subagentsOf(central.sessions)
  if (!list.length && view === 'all') return null
  const parent = new Map(central.sessions.map((s) => [s.sessionId, s]))
  return (
    <Group id="subs" title={t('torre.central.vista.subs')} count={list.length}>
      {list.map((s) => {
        const bot = botName(bots, s.botId)
        const from = s.parentSessionId ? parent.get(s.parentSessionId) : null
        const open = goTo(s.conversationId, s.botId)
        return (
          <button key={s.sessionId} className="central-row" data-subagent={s.sessionId} disabled={!open} onClick={() => open?.()}
            aria-label={t('torre.central.abrirThread', { nome: isolado(bot?.name ?? '') })}>
            <Icon name={s.place === 'cloud' ? 'cloud' : 'desktopcomputer'} size={13} />
            <span className="central-row-title" dir="auto">{s.title || t('torre.central.subagente')}</span>
            <span className="central-row-sub">
              {bot ? <bdi>{bot.name}</bdi> : null}{from ? <> · {t('torre.central.de', { thread: isolado(threadTitle(t, from, bots)) })}</> : null} · {t(`torre.central.lugar.${s.place}`)}
            </span>
            <span className="central-row-end">{since(t, s.lastUsedAt, now)}</span>
          </button>
        )
      })}
      <Omitted n={view === 'subs' ? central.sessionsOmitted : 0} />
    </Group>
  )
}
