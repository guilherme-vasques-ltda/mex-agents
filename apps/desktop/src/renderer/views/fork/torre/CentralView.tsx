// Central do Berga (docs/features/mission-board.md): barra de seções e blocos de tarefas, threads e subagentes, no
// formato de lista do Linear. Só desenha o campo `central` da fotografia do Hub e envia intenções de navegação.
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react'
import {
  activityOf, ago, childrenOf, feedOf, groupTasks, openTaskCount, subagentsOf, tasksOfThread, threadsOf,
  type Central, type CentralActivity, type CentralSession, type CentralTask,
} from '@shared/fork-torre-central'
import { editOrigin } from '@shared/composer-segments'
import { tratarColagem } from '@shared/fork-senha-colada-campo'
import { useComposerInput } from '../../../lib/use-composer-input'
import { answerView, type QuestionView, type Responder } from './responder'
import { submitDraft, type QuestionDrafts } from './rascunhos-pergunta'
import type { Observation, TowerBot } from '@shared/fork-torre'
import { isolado } from '@shared/bidi'
import { localeDe } from '../../../lib/fork-i18n/index.ts'
import { useIdioma, useT, type Tradutor } from '../../../lib/fork-i18n/estado'
import { Icon } from '../../../components/Icon'
import { columnName } from '../projetos/ProjetosView'
import { PriorityMark, StateDot } from '../projetos/TarefasView'
import './central.css'

export type CentralView = 'all' | 'need' | 'tasks' | 'threads' | 'subs'
/** A página aberta dentro da Central: uma tarefa ou uma sessão (thread ou subagente). */
export type CentralOpen = { kind: 'task'; projectId: string; taskId: string } | { kind: 'session'; sessionId: string }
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
  onOpen: (open: CentralOpen) => void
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

const openTask = (task: CentralTask): CentralOpen => ({ kind: 'task', projectId: task.projectId, taskId: task.taskId })

function Tasks({ central, bots, now, face, onOpen, view }: Inner) {
  const t = useT()
  if (!central.tasks.length) return view === 'tasks' ? <p className="central-empty">{t('torre.central.vazio.tarefas')}</p> : null
  const threads = new Map(central.sessions.map((s) => [s.sessionId, s]))
  return (
    <>
      {groupTasks(central.tasks).filter((g) => g.tasks.length || g.group !== 'blocked').map(({ group, tasks }) => (
        <Group key={group} id={group} title={columnName(t, group)} count={tasks.length}>
          {tasks.map((task) => <TaskRow key={`${task.projectId}:${task.taskId}`} task={task} threads={threads} bots={bots} now={now} face={face} onOpen={onOpen} />)}
        </Group>
      ))}
      <Omitted n={central.tasksOmitted} />
    </>
  )
}

function TaskRow({ task, threads, bots, now, face, onOpen }: { task: CentralTask; threads: ReadonlyMap<string, CentralSession>; bots: readonly TowerBot[]; now: number; face: Inner['face']; onOpen: Inner['onOpen'] }) {
  const t = useT()
  const bot = botName(bots, task.assigneeBotId)
  const thread = task.sessionIds.map((id) => threads.get(id)).find(Boolean)
  return (
    <button className="central-row" data-task={task.code}
      aria-label={t('torre.central.abrirTarefa', { codigo: task.code, titulo: isolado(task.title) })} onClick={() => onOpen(openTask(task))}>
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
}

function threadTitle(t: Tradutor, s: CentralSession, bots: readonly TowerBot[]) {
  return s.title || (s.principal ? t('torre.central.threadPrincipal') : botName(bots, s.botId)?.name ?? t('torre.central.thread'))
}

function Threads({ central, bots, now, face, onOpen, view }: Inner) {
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
        return (
          <button key={s.sessionId} className="central-row" data-thread={s.sessionId} onClick={() => onOpen({ kind: 'session', sessionId: s.sessionId })}
            aria-label={t('torre.central.abrirSessao', { titulo: isolado(threadTitle(t, s, bots)), nome: isolado(bot?.name ?? '') })}>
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

function Subagents({ central, bots, now, onOpen, view }: Inner) {
  const t = useT()
  const list = subagentsOf(central.sessions)
  if (!list.length && view === 'all') return null
  const parent = new Map(central.sessions.map((s) => [s.sessionId, s]))
  return (
    <Group id="subs" title={t('torre.central.vista.subs')} count={list.length}>
      {list.map((s) => {
        const bot = botName(bots, s.botId)
        const from = s.parentSessionId ? parent.get(s.parentSessionId) : null
        return (
          <button key={s.sessionId} className="central-row" data-subagent={s.sessionId} onClick={() => onOpen({ kind: 'session', sessionId: s.sessionId })}
            aria-label={t('torre.central.abrirSessao', { titulo: isolado(s.title || t('torre.central.subagente')), nome: isolado(bot?.name ?? '') })}>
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

// MARK: páginas da tarefa e da sessão

export interface CentralPageProps {
  open: CentralOpen
  central: Observation<Central>
  bots: readonly TowerBot[]
  now: number
  face: (bot: TowerBot, size: number) => ReactNode
  onOpen: (open: CentralOpen) => void
  onBack: () => void
  /** Abre a tarefa na página completa de Projetos; ausente, sem botão. */
  onOpenFull: ((task: CentralTask) => void) | null
  goTo: (conversationId: string, botId: string) => (() => void) | null
  /** Falar com o bot: a mesma regra de responder perguntas (só no Pessoal, com conexão). */
  talk: { view: QuestionView; responder: Responder | null; drafts: QuestionDrafts }
}

/** A página aberta; se ela saiu da fotografia do Hub, diz isso e oferece voltar. */
export function CentralPage(p: CentralPageProps) {
  const t = useT()
  const title = useRef<HTMLHeadingElement>(null)
  const key = p.open.kind === 'task' ? `${p.open.projectId}:${p.open.taskId}` : p.open.sessionId
  useEffect(() => { title.current?.focus() }, [key])
  const back = <button className="torre-link central-back" onClick={p.onBack}><Icon name="chevron.left" size={11} /> {t('torre.central.voltar')}</button>
  const c = p.central.availability === 'available' ? p.central.value : null
  const open = p.open
  const task = c && open.kind === 'task' ? c.tasks.find((x) => x.projectId === open.projectId && x.taskId === open.taskId) ?? null : null
  const session = c && open.kind === 'session' ? c.sessions.find((x) => x.sessionId === open.sessionId) ?? null : null
  if (!c || (!task && !session)) {
    return (
      <section className="central-page">
        {back}
        <h2 ref={title} tabIndex={-1} className="central-page-title">{t(c ? 'torre.central.sumiu' : 'torre.central.indisponivel')}</h2>
      </section>
    )
  }
  return task
    ? <TaskPage {...p} central={c} task={task} back={back} titleRef={title} />
    : <SessionPage {...p} central={c} session={session!} back={back} titleRef={title} />
}

type PageInner = Omit<CentralPageProps, 'central'> & { central: Central; back: ReactNode; titleRef: React.RefObject<HTMLHeadingElement | null> }

function TaskPage({ central, task, bots, now, face, onOpen, onOpenFull, goTo, talk, back, titleRef }: PageInner & { task: CentralTask }) {
  const t = useT()
  const bot = botName(bots, task.assigneeBotId)
  const linked = task.sessionIds.map((id) => central.sessions.find((s) => s.sessionId === id)).filter((s): s is CentralSession => !!s)
  const sessions = [...linked, ...linked.flatMap((s) => childrenOf(s, central.sessions)).filter((s) => !linked.includes(s))]
  return (
    <section className="central-page" data-page-task={task.code}>
      {back}
      <p className="central-page-crumb"><bdi>{task.projectName}</bdi> · <span className="central-code">{task.code}</span></p>
      <h2 ref={titleRef} tabIndex={-1} className="central-page-title" dir="auto">{task.title}</h2>
      <div className="central-facts">
        <span className="central-fact"><StateDot state={task.state} /> {columnName(t, task.state)}</span>
        {task.priority ? <span className="central-fact"><PriorityMark priority={task.priority} /></span> : null}
        <span className="central-fact">{bot ? <>{face(bot, 16)} <bdi>{bot.name}</bdi></> : t('torre.central.semResponsavel')}</span>
        {onOpenFull ? <button className="torre-button" onClick={() => onOpenFull(task)}><Icon name="list.bullet.rectangle" size={12} /> {t('torre.central.abrirEmTarefas')}</button> : null}
      </div>
      {task.description ? <p className="central-page-text" dir="auto">{task.description}</p> : null}
      <Feed activity={activityOf(task, central.activity)} partial={central.activityOmitted > 0} bots={bots} now={now} />
      {sessions.length ? (
        <Group id="sessions" title={t('torre.central.sessoesDaTarefa')} count={sessions.length}>
          {sessions.map((s) => <SessionRow key={s.sessionId} session={s} bots={bots} now={now} onOpen={onOpen} />)}
        </Group>
      ) : null}
      {bot ? <TalkBox chat={bot.botId} botId={bot.botId} main name={bot.name} talk={talk} onOpen={goTo(bot.botId, bot.botId)} /> : <p className="central-note">{t('torre.central.falar.semResponsavel')}</p>}
    </section>
  )
}

function SessionPage({ central, session, bots, now, face, onOpen, goTo, talk, back, titleRef }: PageInner & { session: CentralSession }) {
  const t = useT()
  const bot = botName(bots, session.botId)
  const parent = session.parentSessionId ? central.sessions.find((s) => s.sessionId === session.parentSessionId) ?? null : null
  const children = childrenOf(session, central.sessions)
  const tasks = tasksOfThread(session, central.tasks)
  const threads = new Map(central.sessions.map((s) => [s.sessionId, s]))
  const open = goTo(session.conversationId, session.botId)
  const title = session.parentSessionId ? session.title || t('torre.central.subagente') : threadTitle(t, session, bots)
  return (
    <section className="central-page" data-page-session={session.sessionId}>
      {back}
      {parent ? <p className="central-page-crumb"><button className="torre-link" onClick={() => onOpen({ kind: 'session', sessionId: parent.sessionId })}>{t('torre.central.de', { thread: isolado(threadTitle(t, parent, bots)) })}</button></p> : null}
      <h2 ref={titleRef} tabIndex={-1} className="central-page-title" dir="auto">{title}</h2>
      <div className="central-facts">
        {bot ? <span className="central-fact">{face(bot, 16)} <bdi>{bot.name}</bdi></span> : null}
        <span className="central-fact"><Icon name={session.place === 'cloud' ? 'cloud' : 'desktopcomputer'} size={12} /> {t(`torre.central.lugar.${session.place}`)}</span>
        <span className="central-fact">{since(t, session.lastUsedAt, now)}</span>
        <button className="torre-button" disabled={!open} onClick={() => open?.()}>{t('torre.abrirConversa')}</button>
      </div>
      {tasks.length ? (
        <Group id="tasks" title={t('torre.central.vista.tasks')} count={tasks.length}>
          {tasks.map((task) => <TaskRow key={`${task.projectId}:${task.taskId}`} task={task} threads={threads} bots={bots} now={now} face={face} onOpen={onOpen} />)}
        </Group>
      ) : null}
      {children.length ? (
        <Group id="subs" title={t('torre.central.vista.subs')} count={children.length}>
          {children.map((s) => <SessionRow key={s.sessionId} session={s} bots={bots} now={now} onOpen={onOpen} />)}
        </Group>
      ) : null}
      <TalkBox chat={session.conversationId} botId={session.botId} main={session.principal} name={bot?.name ?? ''} talk={talk} onOpen={open} />
    </section>
  )
}

function SessionRow({ session: s, bots, now, onOpen }: { session: CentralSession; bots: readonly TowerBot[]; now: number; onOpen: Inner['onOpen'] }) {
  const t = useT()
  const bot = botName(bots, s.botId)
  const title = s.parentSessionId ? s.title || t('torre.central.subagente') : threadTitle(t, s, bots)
  return (
    <button className="central-row" data-session={s.sessionId} onClick={() => onOpen({ kind: 'session', sessionId: s.sessionId })}
      aria-label={t('torre.central.abrirSessao', { titulo: isolado(title), nome: isolado(bot?.name ?? '') })}>
      <Icon name={s.parentSessionId ? 'arrow.triangle.branch' : 'bubble.left'} size={13} />
      <span className="central-row-title" dir="auto">{title}</span>
      <span className="central-row-sub">{bot ? <bdi>{bot.name}</bdi> : null}{bot ? ' · ' : ''}{t(`torre.central.lugar.${s.place}`)}</span>
      <span className="central-row-end">{since(t, s.lastUsedAt, now)}</span>
    </button>
  )
}

function who(t: Tradutor, a: CentralActivity, bots: readonly TowerBot[]) {
  if (a.author.kind === 'owner') return t('torre.central.voce')
  if (a.author.kind === 'system') return t('torre.central.sistema')
  return botName(bots, a.author.botId)?.name ?? t('torre.central.botDeFora')
}

/** O histórico da tarefa, do mais antigo ao mais novo; mudanças seguidas ficam numa linha que abre. */
function Feed({ activity, partial, bots, now }: { activity: readonly CentralActivity[]; partial: boolean; bots: readonly TowerBot[]; now: number }) {
  const t = useT()
  const line = (a: CentralActivity, i: number) => (
    <li key={i} className="central-event"><b><bdi>{who(t, a, bots)}</bdi></b> <span dir="auto">{a.summary}</span> <time dateTime={new Date(a.at).toISOString()}>{since(t, a.at, now)}</time></li>
  )
  const feed = feedOf(activity, [])
  return (
    <section className="central-feed" aria-labelledby="central-feed-title">
      <h3 id="central-feed-title">{t('torre.central.atividade')}</h3>
      {feed.length ? (
        <ol>
          {feed.map((item, i) => item.kind !== 'updates' ? null : item.items.length === 1 ? line(item.items[0]!, i) : (
            <li key={i}>
              <details className="central-updates">
                <summary>{t.plural('torre.central.atualizacoes', item.items.length)} · {since(t, item.at, now)}</summary>
                <ol>{item.items.map(line)}</ol>
              </details>
            </li>
          ))}
        </ol>
      ) : <p className="central-empty">{t('torre.central.semAtividade')}</p>}
      {partial ? <p className="central-more">{t('torre.central.atividadeParcial')}</p> : null}
    </section>
  )
}

const noSubscribe = () => () => {}

/**
 * Falar com o bot daqui: escrever na conversa dele, pelo mesmo `send` e a mesma origem humana do composer (a mesma
 * intenção de responder uma pergunta). Fora do Pessoal ou sem conexão, só Abrir conversa, com o motivo.
 * Colagem que parece senha não entra: aqui não há o aviso do cofre do composer, então a caixa recusa e manda para a conversa.
 */
function TalkBox({ chat, botId, main, name, talk, onOpen }: { chat: string; botId: string; main: boolean; name: string; talk: CentralPageProps['talk']; onOpen: (() => void) | null }) {
  const t = useT()
  const { input, bind } = useComposerInput<HTMLTextAreaElement>()
  const { responder, drafts } = talk
  const id = `falar:${chat}`
  const read = () => drafts.get(id)
  const draft = useSyncExternalStore(drafts.subscribe, read, read)
  const [sent, setSent] = useState(false)
  const [senhaRecusada, setSenhaRecusada] = useState(false)
  const readState = () => (responder && draft.nonce ? responder.sendState(chat, draft.nonce) : null)
  const state = useSyncExternalStore(responder?.subscribe ?? noSubscribe, readState, readState)
  const bloqueado = useSyncExternalStore(responder?.subscribeBloqueio ?? noSubscribe, () => responder?.envioBloqueado?.(chat) ?? false, () => false)
  useEffect(() => {
    if (state !== 'accepted') return
    drafts.discard(id)
    setSent(true)
  }, [state, drafts, id])
  const canTalk = talk.view.kind === 'answer' && !!responder && chat === botId && main
  const step = answerView(state)
  const submit = () => { if (responder && canTalk) submitDraft(responder, drafts, id, chat) }
  return (
    <section className="central-talk" aria-labelledby={`central-talk-${botId}`}>
      <h3 id={`central-talk-${botId}`}>{t('torre.central.falar.titulo', { nome: isolado(name) })}</h3>
      {canTalk ? (
        <form className="torre-question-form" onSubmit={(e) => { e.preventDefault(); submit() }}>
          <textarea ref={bind} className="torre-question-field" rows={2} value={draft.text} readOnly={!step.editable} dir="auto"
            placeholder={t('torre.central.falar.placeholder')} aria-label={t('torre.central.falar.titulo', { nome: isolado(name) })}
            onChange={(e) => {
              const { kind, range } = input.change(draft.text, e.target.value)
              setSent(false)
              setSenhaRecusada(false)
              drafts.set(id, { botId, text: e.target.value, origin: editOrigin(draft.text, e.target.value, draft.origin, kind, range) })
            }}
            onPaste={(e) => {
              const colado = e.clipboardData.getData('text/plain').replace(/\r\n?/g, '\n')
              if (!colado || !tratarColagem(draft.text, e.currentTarget.selectionStart, e.currentTarget.selectionEnd, colado)) return
              e.preventDefault()
              setSenhaRecusada(true)
            }}
            onKeyDown={(e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); submit() } }} />
          <button type="submit" className="torre-button is-primary" disabled={!step.editable || bloqueado || !draft.text.trim()} aria-busy={step.busy || undefined}>{t(step.button === 'torre.resp.enviar' ? 'torre.central.falar.enviar' : step.button)}</button>
        </form>
      ) : null}
      <p className="central-note" role="status">
        {canTalk ? (sent ? t('torre.central.falar.enviada') : step.nota ? t(step.nota) : t('torre.central.falar.nota'))
          : talk.view.kind === 'answer' ? t('torre.central.falar.soConversaDoBot') : t(talk.view.nota)}
        {' '}<button className="torre-link" disabled={!onOpen} onClick={() => onOpen?.()}>{t('torre.abrirConversa')}</button>
      </p>
      {senhaRecusada && canTalk ? <p className="torre-question-alert" role="alert">{t('torre.central.falar.senhaColada')}</p> : null}
      {bloqueado && canTalk ? <p className="torre-question-alert" role="alert">{t('conversa.compositor.senha.envioBloqueado')}</p> : null}
      {step.alert ? <p className="torre-question-alert" role="alert">{t('torre.alertaTexto', { alerta: t(step.alert) })}</p> : null}
    </section>
  )
}
