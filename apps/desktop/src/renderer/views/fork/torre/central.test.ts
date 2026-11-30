import assert from 'node:assert/strict'
import test from 'node:test'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'
import { runInNewContext } from 'node:vm'
import { build } from 'esbuild'
import { feedOf, groupTasks, parseCentral, tasksOfThread } from '../../../../shared/fork-torre-central.ts'

// Central do Berga: a página real, com só o rosto e o ícone trocados, como nas outras provas da Torre.
const bundle = await build({
  stdin: { contents: `export { TorrePage } from './views/fork/torre/TorreView';
    export { parseTowerSnapshot } from '../shared/fork-torre';
    export { idiomaPref } from './lib/fork-i18n/estado';
    export { createElement } from 'react'; export { renderToStaticMarkup } from 'react-dom/server';`,
    resolveDir: fileURLToPath(new URL('../../../', import.meta.url)), loader: 'ts' },
  bundle: true, platform: 'node', format: 'cjs', write: false, jsx: 'automatic',
  alias: { '@shared': fileURLToPath(new URL('../../../../shared', import.meta.url)) },
  plugins: [{ name: 'marcadores', setup(b) {
    b.onResolve({ filter: /\/components\/Icon$/ }, () => ({ path: 'icon', namespace: 'marker' }))
    b.onResolve({ filter: /\/fork\/avatars\/Avatar$/ }, () => ({ path: 'avatar', namespace: 'marker' }))
    b.onLoad({ filter: /.*/, namespace: 'marker' }, () => ({ contents: 'export function Icon() { return null }; export function DonnabotAvatar() { return null }', loader: 'js' }))
  } }],
  loader: { '.css': 'empty', '.jpg': 'empty', '.png': 'empty', '.svg': 'empty', '.webp': 'empty' },
  define: { 'process.env.NODE_ENV': '"production"', 'import.meta.env.BASE_URL': '"/"' },
})
const media = () => ({ matches: false, addEventListener() {}, removeEventListener() {} })
const module = { exports: {} as Record<string, any> }
runInNewContext(bundle.outputFiles[0]!.text, { module, exports: module.exports, require: createRequire(import.meta.url),
  window: { codync: { platform: 'linux' }, addEventListener() {}, removeEventListener() {}, matchMedia: media, devicePixelRatio: 1 },
  matchMedia: media, localStorage: { getItem: () => null, setItem() {}, removeItem() {} }, crypto, TextEncoder, URLSearchParams, console, setTimeout, clearTimeout, queueMicrotask })
const m = module.exports

const NOW = 10 * 3_600_000
const min = 60_000
const observed = (value: unknown) => ({ availability: 'available', source: 'hub', coverage: 'space', value })
const task = (taskId: string, title: string, state: string, extra: Record<string, unknown> = {}) => ({
  projectId: 'p1', projectName: 'Berga', taskId, parentTaskId: null, title, description: '', state, assigneeBotId: 'b1',
  priority: 'high', dueAt: null, touchedAt: NOW - 5 * min, sessionIds: [], ...extra,
})
const session = (sessionId: string, extra: Record<string, unknown> = {}) => ({
  sessionId, botId: 'b1', conversationId: 'c1', title: 'Viagem a Lisboa', principal: false, parentSessionId: null, depth: 0,
  createdAt: NOW - 20 * min, lastUsedAt: NOW - 2 * min, place: 'computer', ...extra,
})
const work = {
  tasks: [task('t1', 'Organizar a viagem', 'in_progress', { sessionIds: ['s1'] }), task('t2', 'Somar o custo', 'blocked'), task('t3', 'Ver o visto', 'done')],
  tasksOmitted: 0,
  activity: [{ projectId: 'p1', taskId: 't1', at: NOW - min, author: { kind: 'bot', botId: 'b1' }, action: 'task_updated', summary: 'x' }],
  activityOmitted: 0,
  sessions: [session('s1'), session('s2', { title: 'Comparar voos', parentSessionId: 's1', depth: 1, place: 'cloud' })],
  sessionsOmitted: 0,
}
const empty = { tasks: [], tasksOmitted: 0, activity: [], activityOmitted: 0, sessions: [], sessionsOmitted: 0 }
const failed = { items: [{ key: 'r1', requesterBotId: 'b1', targetBotId: 'b2', state: 'finished', reason: null, outcome: 'failed', mode: 'wait', endedAt: NOW - 11 * min }], omitted: 0 }
const bots = [
  { botId: 'b1', name: 'Berga', usage: {}, runtime: observed({ status: 'working' }), pending: observed([]) },
  { botId: 'b2', name: 'Financeiro', usage: {}, runtime: observed({ status: 'idle' }), pending: observed([]) },
]
const render = (central: unknown, opts: { stale?: boolean; view?: string; requests?: unknown; language?: string; open?: unknown; responder?: unknown; personalSpaceId?: string } = {}) => {
  m.idiomaPref.set(opts.language ?? 'pt-BR')
  const snapshot = m.parseTowerSnapshot({ version: 1, hubId: 'h', spaceId: 's', snapshotId: 'ss', collectedAt: NOW, bots,
    central, interBotRequests: opts.requests }, { hubId: 'h', spaceId: 's' })
  return (m.renderToStaticMarkup(m.createElement(m.TorrePage, {
    session: { snapshot, phase: { kind: 'ready' }, link: opts.stale ? 'offline' : 'live', events: 'live', stale: opts.stale ?? false, notice: null, offlineSince: opts.stale ? NOW - 5 * min : null },
    spaceName: 'Pessoal', computerName: 'Computador', personalSpaceId: opts.personalSpaceId ?? 's', initialView: opts.view, initialOpen: opts.open, responder: opts.responder, onOpenTask() {},
    onNavigate() {}, onRetry() {}, onTimes() {}, onUsage() {},
  })) as string).replace(/[\u2066-\u2069]/g, '')
}

test('com trabalho: barra de seções com contagens, tarefas por estado com código curto, threads e subagentes', () => {
  const html = render(observed(work))
  assert.match(html, /Central do Berga/)
  for (const v of ['Tudo', 'Precisa de você', 'Tarefas', 'Threads', 'Subagentes']) assert.match(html, new RegExp(`<span>${v}</span>`))
  assert.match(html, /data-view="tasks"[^>]*>.*?<span>Tarefas<\/span><span class="central-nav-n">2<\/span>/)
  assert.match(html, /data-task="BER-1"/)
  assert.match(html, /data-task="BER-2"/)
  assert.match(html, /Organizar a viagem/)
  assert.doesNotMatch(html, /data-thread=|data-subagent=/)
  assert.match(render(observed(work), { view: 'threads' }), /data-thread="s1"/)
  const subs = render(observed(work), { view: 'subs' })
  assert.match(subs, /data-subagent="s2"/)
  assert.match(subs, /de Viagem a Lisboa · na nuvem/)
  assert.match(html, /há 5 min/)
})

test('vazio: sem tarefas e sem sessões, a seção diz que não há nada; indisponível avisa sem inventar lista', () => {
  assert.match(render(observed(empty), { view: 'tasks' }), /Nenhuma tarefa neste Space\./)
  assert.doesNotMatch(render(observed(empty)), /data-thread|data-subagent|data-task/)
  for (const central of [undefined, { availability: 'unavailable' }, observed({ ...work, tasks: [{ taskId: 'sem-campos' }] })]) {
    const html = render(central)
    assert.match(html, /Tarefas, threads e subagentes não chegaram deste Hub\./)
    assert.doesNotMatch(html, /data-task/)
  }
})

test('pedido falho continua à vista em Tudo junto das tarefas', () => {
  const html = render(observed(work), { requests: observed(failed) })
  assert.match(html, /data-task="BER-1"/)
  assert.match(html, /Pedidos entre bots/)
  assert.match(html, /Falhou/)
})

test('sem conexão: a Central mostra como estava, com a faixa de sem conexão', () => {
  const html = render(observed(work), { stale: true })
  assert.match(html, /is-offline/)
  assert.match(html, /data-task="BER-1"/)
})

test('todos os idiomas têm os textos da Central (sem chave crua)', () => {
  for (const language of ['pt-BR', 'en', 'es', 'fr', 'zh-CN', 'ar-AE']) {
    const html = render(observed(work), { language })
    assert.doesNotMatch(html, /torre\.central\./, language)
  }
})

test('parser: código curto por Projeto, item estranho torna tudo indisponível, grupos e feed', () => {
  const c = parseCentral({ ...work, tasks: [...work.tasks, task('x', 'Outro', 'review', { projectId: 'p2', projectName: 'Ágata 7' })] })!
  assert.deepEqual(c.tasks.map((t) => t.code), ['BER-1', 'BER-2', 'BER-3', 'AGA-1'])
  assert.equal(parseCentral({ ...work, sessions: [{ ...session('s9'), place: 'outro' }] }), null)
  assert.equal(parseCentral({ ...work, activity: [{ ...work.activity[0], author: { kind: 'estranho' } }] }), null)
  assert.deepEqual(groupTasks(c.tasks).map((g) => [g.group, g.tasks.length]), [['review', 1], ['in_progress', 1], ['blocked', 1], ['backlog', 0], ['done', 1]])
  assert.deepEqual(tasksOfThread(c.sessions[0]!, c.tasks).map((t) => t.code), ['BER-1'])
  const comment = { id: 'k', at: NOW, author: { kind: 'owner' }, text: 'ok' } as never
  const feed = feedOf([...c.activity, { ...c.activity[0]!, at: NOW - 2 * min, author: { kind: 'owner' } }], [comment])
  assert.deepEqual(feed.map((f) => f.kind), ['updates', 'comment'])
  assert.equal(feed[0]!.kind === 'updates' && feed[0]!.items.length, 2)
})

const responder = { entry: () => null, respond() {}, answering: () => null, hostName: 'Hub', answer: () => 'n1', sendState: () => null, subscribe: () => () => {} }

test('página da tarefa: abre dentro da Central com atividade, threads e subagentes ligados e a caixa para falar com o bot', () => {
  const html = render(observed(work), { open: { kind: 'task', projectId: 'p1', taskId: 't1' }, responder })
  assert.match(html, /data-page-task="BER-1"/)
  assert.match(html, /Voltar à Central/)
  assert.match(html, /Atividade/)
  assert.match(html, /<b><bdi>Berga<\/bdi><\/b> <span dir="auto">x<\/span>/)
  assert.match(html, /data-session="s1"/)
  assert.match(html, /data-session="s2"/)
  assert.match(html, /Abrir em Tarefas/)
  assert.match(html, /Falar com Berga/)
  assert.match(html, /<textarea/)
  assert.doesNotMatch(html, /data-task="BER-2"/)
})

test('falar com o bot: só no Pessoal, com conexão, e só na conversa do próprio bot', () => {
  const fora = render(observed(work), { open: { kind: 'task', projectId: 'p1', taskId: 't1' }, responder, personalSpaceId: 'outro' })
  assert.match(fora, /Falar com Berga/)
  assert.doesNotMatch(fora, /<textarea/)
  const semConexao = render(observed(work), { open: { kind: 'task', projectId: 'p1', taskId: 't1' }, responder, stale: true })
  assert.doesNotMatch(semConexao, /<textarea/)
  const semResponder = render(observed(work), { open: { kind: 'task', projectId: 'p1', taskId: 't1' } })
  assert.doesNotMatch(semResponder, /<textarea/)
  const sub = render(observed(work), { open: { kind: 'session', sessionId: 's2' }, responder })
  assert.match(sub, /data-page-session="s2"/)
  assert.match(sub, /de Viagem a Lisboa/)
  assert.match(sub, /Daqui só dá para escrever na conversa do bot\./)
  assert.doesNotMatch(sub, /<textarea/)
  const extra = { ...work, sessions: [...work.sessions, session('s3', { conversationId: 'b1', title: 'Lisboa' })] }
  const outra = render(observed(extra), { open: { kind: 'session', sessionId: 's3' }, responder })
  assert.match(outra, /data-page-session="s3"/)
  assert.match(outra, /Daqui só dá para escrever na conversa do bot\./)
  assert.doesNotMatch(outra, /<textarea/)
  const principal = render(observed({ ...work, sessions: [...work.sessions, session('s4', { conversationId: 'b1', principal: true })] }), { open: { kind: 'session', sessionId: 's4' }, responder })
  assert.match(principal, /<textarea/)
})

test('página da thread: tarefas e subagentes dela; página que saiu da fotografia avisa', () => {
  const html = render(observed(work), { open: { kind: 'session', sessionId: 's1' }, responder })
  assert.match(html, /data-page-session="s1"/)
  assert.match(html, /data-task="BER-1"/)
  assert.match(html, /data-session="s2"/)
  assert.match(html, /aria-label="Abrir Comparar voos, de Berga"/)
  assert.match(render(observed(work), { open: { kind: 'task', projectId: 'p1', taskId: 'sumiu' } }), /Isto não está mais na Central\./)
  assert.match(render({ availability: 'unavailable' }, { open: { kind: 'session', sessionId: 's1' } }), /Tarefas, threads e subagentes não chegaram deste Hub\./)
})

test('todos os idiomas têm os textos das páginas da Central (sem chave crua)', () => {
  for (const language of ['pt-BR', 'en', 'es', 'fr', 'zh-CN', 'ar-AE']) {
    for (const open of [{ kind: 'task', projectId: 'p1', taskId: 't1' }, { kind: 'session', sessionId: 's2' }]) {
      assert.doesNotMatch(render(observed(work), { language, open, responder }), /torre\.central\./, language)
    }
  }
})
