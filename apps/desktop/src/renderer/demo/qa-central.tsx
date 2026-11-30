// Entrada exclusiva da QA via Vite: a página real da Central do Berga com dados de exemplo no formato do Hub
// (`donnaControlTower` com `central`). Não é importada pelo app nem usa um Hub real. ?estado=trabalho|vazio|falha|offline
// e ?abrir=t1 (página da tarefa) ou ?abrir=s3 (página da sessão).
import './bridge'
import { createRoot } from 'react-dom/client'
import { parseTowerSnapshot } from '@shared/fork-torre'
import { TorrePage } from '../views/fork/torre/TorreView'
import type { CentralOpen, CentralView } from '../views/fork/torre/CentralView'
import { idiomaPref } from '../lib/fork-i18n/estado'
import '../styles/tokens.css'
import '../styles/fonts.css'
import '../styles/theme.css'

const params = new URLSearchParams(location.search)
const estado = params.get('estado') ?? 'trabalho'
const agora = Date.now()
const min = 60_000
const ok = (value: unknown) => ({ availability: 'available', source: 'qa', coverage: 'qa', value })
const bot = (botId: string, name: string, status: string, extra: Record<string, unknown> = {}) => ({
  botId, name, title: null, avatarColor: 'orange', avatarShape: 'circle', avatarConfig: null, open: null,
  runtime: ok({ status, activity: null, startedAt: agora - 14 * min, reason: null, resumeAt: null }), pending: ok([]), questions: ok([]), queue: ok(0),
  usage: { dailyBotTokens: { availability: 'unavailable' }, subscriptionLimit: { availability: 'unavailable' }, contextTokens: { availability: 'unavailable' } }, ...extra,
})
const conversa = (id: string) => ({ conversationId: id, revision: 1 })
const trabalho = estado !== 'vazio'
const bots = [
  bot('berga', 'Berga', trabalho ? 'needsInput' : 'idle', trabalho ? { questions: ok([{ entryId: 'q1', conversation: conversa('c-berga'), sessionId: null, text: 'Prefere voo direto (mais caro) ou com uma escala?', askedAt: agora - 6 * min }]) } : {}),
  bot('viagem', 'Viagem', trabalho ? 'working' : 'idle'),
  bot('fin', 'Financeiro', trabalho ? 'error' : 'idle'),
  bot('pesq', 'Pesquisa', 'idle'),
]
const task = (n: number, title: string, state: string, who: string, priority: string, ago: number, sessionIds: string[] = []) => ({
  projectId: 'p-berga', projectName: 'Berga', taskId: `t${n}`, parentTaskId: null, title, description: '', state, assigneeBotId: who,
  priority, dueAt: null, touchedAt: agora - ago * min, sessionIds,
})
const session = (id: string, botId: string, title: string, ago: number, extra: Record<string, unknown> = {}) => ({
  sessionId: id, botId, conversationId: `c-${botId}`, title, principal: false, parentSessionId: null, depth: 0,
  createdAt: agora - 30 * min, lastUsedAt: agora - ago * min, place: 'computer', ...extra,
})
const central = trabalho ? {
  tasks: [
    task(1, 'Organizar a viagem a Lisboa em março', 'in_progress', 'berga', 'urgent', 2, ['s1']),
    task(2, 'Achar 3 hotéis perto do Chiado até € 150 a noite', 'in_progress', 'viagem', 'high', 5, ['s2']),
    task(3, 'Somar o custo da viagem no orçamento de março', 'blocked', 'fin', 'high', 11),
    task(4, 'Ver se precisa de visto para Portugal', 'done', 'pesq', 'normal', 40),
    task(5, 'Escolher entre voo direto ou com escala', 'review', 'berga', 'high', 6, ['s1']),
    task(6, 'Responder o e-mail da escola', 'backlog', 'pesq', 'normal', 180),
  ],
  tasksOmitted: 0,
  activity: [
    { projectId: 'p-berga', taskId: 't1', at: agora - 40 * min, author: { kind: 'owner' }, action: 'task_created', summary: 'criou a tarefa' },
    { projectId: 'p-berga', taskId: 't1', at: agora - 12 * min, author: { kind: 'bot', botId: 'berga' }, action: 'task_updated', summary: 'mudou para Em andamento' },
    { projectId: 'p-berga', taskId: 't1', at: agora - 3 * min, author: { kind: 'bot', botId: 'berga' }, action: 'task_updated', summary: 'ligou a thread Viagem a Lisboa' },
  ],
  activityOmitted: 0,
  sessions: [
    session('s1', 'berga', 'Viagem a Lisboa', 1),
    session('s2', 'viagem', 'Hotéis em Lisboa', 3, { place: 'cloud' }),
    session('s3', 'berga', 'Comparar voos GRU → LIS em março', 4, { parentSessionId: 's1', depth: 1, place: 'cloud' }),
    session('s4', 'viagem', 'Busca em 3 sites de hotel', 6, { parentSessionId: 's2', depth: 1, place: 'cloud' }),
  ],
  sessionsOmitted: 0,
} : { tasks: [task(4, 'Marcar a reunião com o contador', 'done', 'pesq', 'normal', 300)], tasksOmitted: 0, activity: [], activityOmitted: 0, sessions: [], sessionsOmitted: 0 }
const pedidos = estado === 'falha' || estado === 'trabalho' || estado === 'offline'
  ? ok({ items: [{ key: 'r1', requesterBotId: 'berga', targetBotId: 'fin', state: 'finished', reason: null, outcome: 'failed', mode: 'wait', endedAt: agora - 11 * min }], omitted: 0 })
  : ok({ items: [], omitted: 0 })
const snapshot = parseTowerSnapshot({ version: 1, hubId: 'qa', spaceId: 'pessoal', snapshotId: 'qa', collectedAt: agora - min, bots, central: ok(central), interBotRequests: pedidos }, { hubId: 'qa', spaceId: 'pessoal' })
const offline = estado === 'offline'
const abrir = params.get('abrir')
const open: CentralOpen | null = abrir?.startsWith('t') ? { kind: 'task', projectId: 'p-berga', taskId: abrir } : abrir ? { kind: 'session', sessionId: abrir } : null
document.documentElement.dataset.theme = params.get('tema') ?? 'light'
idiomaPref.set('pt-BR')
createRoot(document.getElementById('root')!).render(
  <div className="torre-host" style={{ height: '100vh' }}>
    <TorrePage
      session={{ snapshot, phase: { kind: 'ready' }, link: offline ? 'offline' : 'live', events: 'live', stale: offline, notice: null, offlineSince: offline ? agora - 5 * min : null } as never}
      spaceName="Pessoal" computerName="MacBook" personalSpaceId="pessoal" initialView={(params.get('vista') ?? 'all') as CentralView} initialOpen={open}
      onNavigate={() => {}} onRetry={() => {}} onTimes={() => {}} onUsage={() => {}} onOpenTask={() => {}} onProjects={() => {}}
      responder={{ entry: () => null, respond() {}, answering: () => null, hostName: 'MacBook', answer: () => 'qa', sendState: () => null, subscribe: () => () => {} }} />
  </div>,
)
