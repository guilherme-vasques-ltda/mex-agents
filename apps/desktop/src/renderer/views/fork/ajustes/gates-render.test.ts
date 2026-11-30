// Renderização (SSR) dos componentes reais de Ajustes com a capacidade falsa e verdadeira: remover o gate de
// qualquer um deles faz estes testes falharem (o predicado puro está em gates-capacidades.test.ts). O app Web é
// `web: true`; o Desktop, `web` ausente com plataforma conhecida (shared/fork-capacidades.ts).
import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
import { runInNewContext } from 'node:vm'
import test from 'node:test'
import { build, type Plugin } from 'esbuild'
import { CATALOGOS } from '../../../lib/fork-i18n/index.ts'
import { islandLabel } from '../../../../shared/island.ts'
import { catalogo, servico } from '../mercado/dados-de-teste.ts'

const pt = CATALOGOS['pt-BR'] as Record<string, string>
let efeitos: (() => void)[] | undefined

// Os hooks de estado do app (`useSyncExternalStore` sem snapshot de servidor) ganham, só neste bundle, o `getSnapshot`
// também no servidor; sem DOM, o resto é o código real.
const reactNoServidor: Plugin = {
  name: 'react-no-servidor',
  setup(b) {
    b.onResolve({ filter: /^react$/ }, (args) => (args.namespace === 'react-servidor' ? undefined : { path: 'react', namespace: 'react-servidor' }))
    b.onLoad({ filter: /.*/, namespace: 'react-servidor' }, () => ({
      contents: `const R = require(${JSON.stringify(createRequire(import.meta.url).resolve('react'))});
        module.exports = { ...R, useSyncExternalStore: (s, g, gs) => R.useSyncExternalStore(s, g, gs ?? g), useEffect: agendarEfeito };`,
      loader: 'js', resolveDir: new URL('.', import.meta.url).pathname,
    }))
  },
}
const raiz = new URL('../../../', import.meta.url).pathname
const bundle = await build({
  stdin: {
    contents: `export { AccountSettingsCard } from './views/fork/account/AccountSettingsCard';
      export { SettingsView, GeneralSettings } from './views/settings/SettingsView';
      export { ComputersView } from './views/settings/ComputersView';
      export { CustoUso } from './views/fork/custo/CustoUso';
      export { DelegacaoPage } from './views/fork/delegacao/DelegacaoPage';
      export { AtividadePage } from './views/fork/atividade/AtividadePage';
      export { forkFeatures } from '@shared/fork-features';
      export { VozPage } from './views/fork/voz/VozPage';
      export { ContasIaPage } from './views/fork/contas-ia/ContasIaPage';
      export { ContaDetalhe } from './views/fork/contas-ia/ContasDoHub';
      export { BotSettingsPage } from './views/fork/bot-settings/BotSettingsPage';
      export { Catalogo } from './views/fork/mercado/Catalogo';
      export { Ficha } from './views/fork/mercado/Ficha';
      export { LinhaWacli } from './views/fork/whatsapp/PluginsPage';
      export { SparkCliCard } from './views/fork/mail-manager/fork-spark-cli';
      export { EstadoWhatsapp } from './views/fork/whatsapp/estado';
      export { idiomaAtual, idiomaPref } from './lib/fork-i18n/estado';
      export { AppContext, StoreContext } from './store/context';
      export { account } from './store/account';
      export { createElement } from 'react';
      export { renderToStaticMarkup } from 'react-dom/server';`,
    resolveDir: raiz, loader: 'ts',
  },
  bundle: true, platform: 'node', format: 'cjs', write: false, jsx: 'automatic', logLevel: 'silent', plugins: [reactNoServidor],
  resolveExtensions: ['.mjs', '.js', '.mts', '.ts', '.jsx', '.tsx', '.json', '.css'],
  alias: { '@shared': new URL('../../../../shared', import.meta.url).pathname },
  loader: { '.css': 'empty', '.png': 'empty', '.jpg': 'empty', '.svg': 'empty', '.webp': 'empty', '.mp3': 'empty', '.json': 'json' },
  define: { 'process.env.NODE_ENV': '"production"', 'import.meta': '__importMeta' },
})
const salvo = new Map([['appLanguage', JSON.stringify('pt-BR')]])
const storage = { getItem: (k: string) => salvo.get(k) ?? null, setItem() {}, removeItem() {} }
const media = () => ({ matches: false, addEventListener() {}, removeEventListener() {} })
const nada = () => {}
const semParar = () => nada
const window: Record<string, unknown> = {
  addEventListener: nada, removeEventListener: nada, matchMedia: media, devicePixelRatio: 1, localStorage: storage, innerWidth: 1200, innerHeight: 800,
}
const document = { documentElement: { lang: 'pt-BR', dir: 'ltr', dataset: {}, style: { setProperty: nada } }, body: { setAttribute: nada }, addEventListener: nada, removeEventListener: nada, hidden: false }
window.codync = { platform: 'darwin', appScheme: 'donnabot', appVersion: '0.0.0', hostPort: 0, ssh: {}, island: { supported: false } }
const module = { exports: {} }
runInNewContext(bundle.outputFiles[0]!.text, {
  module, exports: module.exports, require: createRequire(import.meta.url), window, document, matchMedia: media, localStorage: storage,
  agendarEfeito: (efeito: () => void) => { efeitos?.push(efeito) },
  navigator: { platform: 'MacIntel', language: 'pt-BR' }, fetch: () => new Promise(() => {}), TextEncoder, URLSearchParams, URL, Intl, console, setTimeout, clearTimeout, queueMicrotask,
  structuredClone, requestAnimationFrame: () => 0, __importMeta: { glob: () => ({}), env: { BASE_URL: '/', DEV: false, PROD: true, MODE: 'test' } },
})
const m = module.exports as {
  AccountSettingsCard: typeof import('../account/AccountSettingsCard').AccountSettingsCard
  SettingsView: typeof import('../../settings/SettingsView').SettingsView
  GeneralSettings: typeof import('../../settings/SettingsView').GeneralSettings
  ComputersView: typeof import('../../settings/ComputersView').ComputersView
  CustoUso: typeof import('../custo/CustoUso').CustoUso
  DelegacaoPage: typeof import('../delegacao/DelegacaoPage').DelegacaoPage
  AtividadePage: typeof import('../atividade/AtividadePage').AtividadePage
  forkFeatures: typeof import('../../../../shared/fork-features').forkFeatures
  VozPage: typeof import('../voz/VozPage').VozPage
  ContasIaPage: typeof import('../contas-ia/ContasIaPage').ContasIaPage
  ContaDetalhe: typeof import('../contas-ia/ContasDoHub').ContaDetalhe
  BotSettingsPage: typeof import('../bot-settings/BotSettingsPage').BotSettingsPage
  Catalogo: typeof import('../mercado/Catalogo').Catalogo
  Ficha: typeof import('../mercado/Ficha').Ficha
  LinhaWacli: typeof import('../whatsapp/PluginsPage').LinhaWacli
  SparkCliCard: typeof import('../mail-manager/fork-spark-cli').SparkCliCard
  EstadoWhatsapp: typeof import('../whatsapp/estado').EstadoWhatsapp
  idiomaAtual: typeof import('../../../lib/fork-i18n/estado').idiomaAtual
  idiomaPref: typeof import('../../../lib/fork-i18n/estado').idiomaPref
  AppContext: typeof import('../../../store/context').AppContext
  StoreContext: typeof import('../../../store/context').StoreContext
  account: typeof import('../../../store/account').account
  createElement: typeof import('react').createElement
  renderToStaticMarkup: typeof import('react-dom/server').renderToStaticMarkup
}

type Aparelho = 'web' | 'desktop'
/** A ponte do aparelho: o Web diz `web: true` (e plataforma `linux`); o Desktop não tem o marcador. */
function aparelho(tipo: Aparelho, extra: Record<string, unknown> = {}) {
  window.codync = {
    platform: tipo === 'web' ? 'linux' : 'darwin', ...(tipo === 'web' ? { web: true } : {}),
    appScheme: 'donnabot', appVersion: '0.0.0', hostPort: 0,
    app: { showInDock: async () => true, launchAtLogin: async () => false },
    island: { supported: false, enabled: async () => false },
    speech: { available: false, locales: () => [], onDeviceUnavailableReason: () => null },
    ssh: {}, accountProfile: {},
    voz: { onChange: semParar, estado: async () => ({}) },
    ...extra,
  }
}

const observavel = { subscribe: () => semParar, getVersion: () => 0 }
const app = (extra: Record<string, unknown> = {}) => ({
  ...observavel, managedStores: [], computers: [], approvals: [], local: null, selectedStore: null, cloud: { ...observavel, computers: [], deviceRegistration: 'idle', isOlderCopy: () => false },
  host: { ...observavel, state: { kind: 'running' } }, spaceMirrors: { active: null, root: () => undefined },
  ...extra,
})
const renderiza = (componente: unknown, props: Record<string, unknown> = {}, contexto: Record<string, unknown> = {}) =>
  m.renderToStaticMarkup(m.createElement(m.AppContext.Provider, { value: app(contexto) as never }, m.createElement(componente as never, props)))

test('Perfil: com a conta entrada, o bloco aparece no Desktop e não no Web (nem a chave crua)', () => {
  m.account.user = { userId: 'u1', email: 'a@b.c' } as never
  m.account.isReady = true
  try {
    aparelho('desktop')
    const desktop = renderiza(m.AccountSettingsCard)
    assert.match(desktop, /account-profile-row/, 'Desktop mostra o perfil')
    aparelho('web')
    const web = renderiza(m.AccountSettingsCard)
    assert.match(web, /account-card/, 'a linha da conta segue no Web')
    assert.doesNotMatch(web, /account-profile-row|webUnavailable/)
    assert.ok(!web.includes(pt['conta.perfil.titulo']!) , 'sem o título Perfil')
  } finally { m.account.user = null }
})

const lista = { grupo: 'general', aba: null, sub: null, lista: false, onGrupo: nada, onAba: nada, onSub: nada, onIr: nada }

test('a lista sem conta (cloudAccess desligado): 8 grupos e Avançado, na ordem da proposta; sem nada para mostrar, Conta e assinatura some', () => {
  aparelho('desktop')
  const html = renderiza(m.SettingsView, lista)
  const nav = html.slice(html.indexOf('<nav'), html.indexOf('</nav>'))
  const nomes = nav.split('<button').slice(1).map((item) => item.replace(/<svg.*?<\/svg>/g, '').replace(/<[^>]+>/g, '').replace(/^[^>]*>/, '').trim())
  assert.deepEqual(nomes, ['Geral', 'Aparência', 'Conversas e voz', 'Como os bots agem', 'Contas de IA e uso', 'Computadores', 'Ajuda e sobre', 'Avançado'])
  assert.ok(!nav.includes(pt['ajustes.grupo.conta']!), 'sem Conta e assinatura')
  assert.match(nav, /role="separator"/, 'um traço antes de Avançado')
  assert.ok(nav.indexOf('role="separator"') < nav.indexOf('Avançado'))
})

test('com cloudAccess, Conta e assinatura aparece primeiro e abre o cartão da conta (ninguém fica sem poder sair)', () => {
  aparelho('desktop')
  m.forkFeatures.cloudAccess = true
  m.account.user = { userId: 'u1', email: 'a@b.c' } as never
  m.account.isReady = true
  try {
    const html = renderiza(m.SettingsView, { ...lista, grupo: 'account' })
    const nav = html.slice(html.indexOf('<nav'), html.indexOf('</nav>'))
    assert.ok(nav.indexOf(pt['ajustes.grupo.conta']!) > 0 && nav.indexOf(pt['ajustes.grupo.conta']!) < nav.indexOf('Geral'), 'primeiro da lista')
    assert.match(html, /<h2[^>]*>Conta e assinatura<\/h2>/)
    assert.match(html, /account-card/, 'o cartão da conta, onde fica o Sair')
  } finally { m.forkFeatures.cloudAccess = false; m.account.user = null }
})

test('Ícone do app: a aba só aparece em Aparência no Desktop', () => {
  const aba = pt['aparencia.icone.pagina']!
  const props = { ...lista, grupo: 'appearance', aba: 'tema' }
  aparelho('desktop')
  assert.ok(renderiza(m.SettingsView, props).includes(aba), 'Desktop tem a aba')
  aparelho('web')
  assert.ok(!renderiza(m.SettingsView, props).includes(aba), 'Web não tem')
  // Abrir direto a aba no Web cai na primeira (nunca numa tela nativa).
  const web = renderiza(m.SettingsView, { ...props, aba: 'icone' })
  assert.match(web, /<h2[^>]*>Aparência<\/h2>/)
  assert.ok(web.includes(pt['ajustes.aparencia.tema']!))
})

test('Contas de IA e uso: a aba Chaves some no Web sem Hub, e a página abre na primeira (não vazia)', () => {
  const props = { ...lista, grupo: 'ai', aba: 'chaves' }
  aparelho('desktop')
  assert.ok(renderiza(m.SettingsView, props).includes(pt['ajustes.aba.chaves']!), 'Desktop tem a aba Chaves')
  aparelho('web')
  const web = renderiza(m.SettingsView, props)
  assert.ok(!web.includes(pt['ajustes.aba.chaves']!), 'Web não tem a aba Chaves')
  assert.ok(web.includes(pt['ajustes.aba.contas']!), 'as demais abas seguem')
})

test('Web: nenhum item de Mac no Geral nem nas abas (Abrir ao iniciar, ícone do app, chaves do computador)', () => {
  aparelho('web')
  const geral = renderiza(m.SettingsView, lista)
  assert.ok(!geral.includes(pt['ajustes.geral.aoIniciar']!) && !geral.includes(pt['ajustes.geral.dock']!))
  const avancado = renderiza(m.SettingsView, { ...lista, grupo: 'advanced', aba: 'computador' })
  assert.ok(!avancado.includes(pt['ajustes.comp.porSsh']!), 'Por SSH fica fora no Web, em Avançado')
})

test('Voz > chaves do computador: o cartão só existe com o cofre do aparelho', () => {
  aparelho('desktop')
  assert.match(renderiza(m.VozPage, { reserva: null, aba: 'chaves' }), /Chaves deste/, 'Desktop mostra as chaves do computador')
  aparelho('web')
  assert.doesNotMatch(renderiza(m.VozPage, { reserva: null, aba: 'chaves' }), /Chaves deste/)
  assert.match(renderiza(m.VozPage, { reserva: null, aba: 'ouvir' }), new RegExp(pt['voz.ajustes.vozParaTexto']!), 'o resto de Voz segue no Web')
})

test('Computadores > Por SSH: a seção e o editor só existem com SSH no aparelho, agora em Avançado > Computador', () => {
  aparelho('desktop')
  const desktop = renderiza(m.ComputersView, { parte: 'ssh' })
  assert.ok(desktop.includes(pt['ajustes.comp.porSsh']!), 'Desktop mostra Por SSH')
  assert.ok(desktop.includes(pt['ajustes.comp.adicionarSsh']!), 'e o botão de adicionar')
  assert.ok(!renderiza(m.ComputersView).includes(pt['ajustes.comp.porSsh']!), 'a página Computadores não o repete')
  aparelho('web')
  const web = renderiza(m.ComputersView, { parte: 'ssh' })
  assert.ok(!web.includes(pt['ajustes.comp.porSsh']!), 'Web não mostra Por SSH')
  assert.ok(!web.includes(pt['ajustes.comp.adicionarSsh']!))
})

// Gates por capacidade do Hub nas telas reais (o predicado puro está em gates-capacidades.test.ts).
const loja = (hello: Record<string, unknown>) => ({ computer: { id: 'c1' }, hello: { hostId: 'h1', ...hello }, spaces: { personalSpaceId: 'p' }, connection: { kind: 'offline' }, connectedClient: null, principalEpoch: 0, hostName: 'teste', ...observavel })
const aberto = (spaceId: string) => ({ computerId: 'c1', hostId: 'h1', spaceId })

test('Pessoal sem o contrato de uso: só os limites do plano e o aviso, sem o resumo do mês nem o seletor Por conta', () => {
  aparelho('desktop')
  const html = renderiza(m.CustoUso, { aba: 'conta', onAba: nada }, { selectedStore: loja({}) })
  assert.ok(html.includes(pt['ajustes.semCapacidade']!), 'o aviso único')
  assert.ok(!html.includes(pt['conversa.custo.resumo']!), 'sem o resumo do mês (soma de todos os Spaces)')
  assert.ok(!html.includes(pt['ajustes.aba.uso.modelo']!), 'sem Por modelo')
})

test('Uso fora do Pessoal, sem o contrato: segue como na main (o painel inteiro), sem o aviso de versão reduzida', () => {
  aparelho('desktop')
  const outro = renderiza(m.CustoUso, { aba: 'conta', onAba: nada }, { selectedStore: loja({}), spaceMirrors: { active: aberto('s2'), root: () => undefined } })
  assert.ok(!outro.includes(pt['ajustes.semCapacidade']!), 'sem o aviso')
  assert.ok(outro.includes(pt['ajustes.aba.uso.modelo']!), 'com o seletor Por conta / Por modelo / Por bot')
})

test('Delegação: outro Space sem o contrato mostra o aviso e não as regras; o Pessoal segue como hoje', () => {
  aparelho('desktop')
  const outro = renderiza(m.DelegacaoPage, {}, { selectedStore: loja({}), spaceMirrors: { active: aberto('s2'), root: () => undefined } })
  assert.ok(outro.includes(pt['ajustes.semCapacidade']!))
  assert.ok(!outro.includes(pt['delegacao.regras.titulo']!))
  const pessoal = renderiza(m.DelegacaoPage, {}, { selectedStore: loja({}), spaceMirrors: { active: aberto('p'), root: () => undefined } })
  assert.ok(!pessoal.includes(pt['ajustes.semCapacidade']!), 'Pessoal: modo legado, sem aviso')
  const comContrato = renderiza(m.DelegacaoPage, {}, { selectedStore: loja({ spaceDelegationContract: 1 }), spaceMirrors: { active: aberto('s2'), root: () => undefined } })
  assert.ok(!comContrato.includes(pt['ajustes.semCapacidade']!), 'com o contrato anunciado, o Space vê as regras')
})

test('Abrir ao iniciar a sessão e cartão Sistema: Desktop mostra; Web esconde o item e o cartão vazio', () => {
  const aoIniciar = pt['ajustes.geral.aoIniciar']!, sistema = pt['ajustes.geral.sistema']!
  aparelho('desktop')
  const desktop = renderiza(m.GeneralSettings, { ativa: true })
  assert.ok(desktop.includes(aoIniciar) && desktop.includes(sistema), 'Desktop mostra o item e o cartão')
  aparelho('web')
  const web = renderiza(m.GeneralSettings, { ativa: true })
  assert.ok(!web.includes(aoIniciar), 'Web sem o item')
  assert.ok(!web.includes(sistema), 'Web sem o cartão Sistema vazio')
  // Com outro item do cartão (a ilha), o cartão fica, mas o item nativo continua fora.
  aparelho('web', { island: { supported: true, enabled: async () => false } })
  const comIlha = renderiza(m.GeneralSettings, { ativa: true })
  assert.ok(comIlha.includes(sistema) && !comIlha.includes(aoIniciar))
})

test('Ajustes Gerais não consulta a ilha indisponível e segue consultando quando suportada', () => {
  const rotulo = pt[islandLabel('darwin')]!
  for (const supported of [false, true]) {
    let consultas = 0
    aparelho('desktop', { island: { supported, enabled: async () => { consultas++; return false } } })
    efeitos = []
    try {
      const html = renderiza(m.GeneralSettings)
      for (const efeito of efeitos) efeito()
      assert.equal(consultas, supported ? 1 : 0)
      assert.equal(html.includes(rotulo), supported)
    } finally { efeitos = undefined }
  }
})

test('Open: Dock, início de sessão e ícone não aparecem nem consultam a ponte', () => {
  let consultas = 0
  const app = {
    showInDock: async () => { consultas++; return true },
    launchAtLogin: async () => { consultas++; return false },
  }
  aparelho('desktop', { appScheme: 'mexerica-open', app })
  efeitos = []
  try {
    const geral = renderiza(m.GeneralSettings)
    for (const efeito of efeitos) efeito()
    assert.equal(consultas, 0)
    assert.ok(!geral.includes(pt['ajustes.geral.dock']!))
    assert.ok(!geral.includes(pt['ajustes.geral.aoIniciar']!))
    assert.ok(!geral.includes(pt['ajustes.geral.sistema']!))
    const direto = renderiza(m.SettingsView, { page: 'app-icon', aba: null, onPage: nada, onAba: nada })
    assert.ok(!direto.includes(pt['aparencia.icone.pagina']!))
    assert.match(direto, /<h2[^>]*>Geral<\/h2>/)
  } finally { efeitos = undefined }
})

test('a linha do wacli mostra as duas versões e só oferece atualizar quando são diferentes', () => {
  const estado = new m.EstadoWhatsapp(() => null)
  estado.leitura = {
    plugin: { enabled: false, mode: 'donna_only', wacli: { installed: true, version: '0.26.1', installedVersion: '0.25.1', state: 'update_available' } },
    transcription: { provider: null, model: null, source: 'none', keyOnHub: false },
    bots: [],
  }
  const render = () => m.renderToStaticMarkup(m.createElement(m.LinhaWacli, { estado }))
  const antiga = render()
  assert.match(antiga, /0\.25\.1/)
  assert.match(antiga, /0\.26\.1/)
  assert.match(antiga, /<button[^>]*>Atualizar<\/button>/)
  Object.assign(estado.leitura.plugin.wacli!, { state: 'ready', installedVersion: '0.26.1' })
  assert.doesNotMatch(render(), /<button/)
})

test('Spark CLI ausente não deixa linha nem botão nos ajustes', () => {
  const render = (version: string | null) => m.renderToStaticMarkup(m.createElement(m.SparkCliCard, {
    version, opening: false, failed: false, open: async () => {},
  }))
  assert.equal(render(null), '')
  assert.match(render('1.4.3'), /Spark CLI.*1\.4\.3/)
  assert.match(render('1.4.3'), /<button[^>]*>Atualizar<\/button>/)
})

test('Open: Ajustes mostra os grupos locais e esconde só Voz e Acesso ao computador', () => {
  aparelho('desktop', { appScheme: 'mexerica-open' })
  const props = { grupo: 'general', aba: null, sub: null, lista: false, onGrupo: nada, onAba: nada, onSub: nada, onIr: nada }
  const html = renderiza(m.SettingsView, props)
  assert.match(html, /<h2[^>]*>Geral<\/h2>/)
  for (const key of ['ajustes.grupo.conta']) assert.ok(!html.includes(pt[key]!), key)
  for (const key of ['ajustes.pagina.aparencia', 'ajustes.grupo.conversasVoz', 'ajustes.grupo.botsAgem', 'ajustes.grupo.contasUso', 'ajustes.pagina.computadoresCurto', 'ajustes.grupo.ajuda', 'ajustes.grupo.avancado']) {
    assert.ok(html.includes(pt[key]!), key)
  }
  const conversas = renderiza(m.SettingsView, { ...props, grupo: 'chat', aba: 'ouvir' })
  assert.match(conversas, /<h2[^>]*>Conversas e voz<\/h2>/)
  for (const key of ['ajustes.aba.ouvir', 'ajustes.aba.vivo']) assert.ok(!conversas.includes(pt[key]!), key)
  const computadores = renderiza(m.SettingsView, { ...props, grupo: 'computers', aba: 'acesso' })
  assert.ok(!computadores.includes(pt['ajustes.pagina.acesso']!.replace(/^/, '>') + '<'), 'sem a aba Acesso ao computador')
  const contas = renderiza(m.SettingsView, { ...props, grupo: 'ai', aba: 'chaves' })
  for (const key of ['ajustes.aba.chaves', 'ajustes.aba.motores']) assert.ok(!contas.includes(pt[key]!), key)
})

test('Catálogo somente de leitura conserva a ficha e não oferece ações de conexão', () => {
  aparelho('desktop', { appScheme: 'mexerica-open' })
  const ficha = servico('sintetico', 'Serviço de teste')
  const props = { catalogo: catalogo([ficha]), contas: [], cofreTrancado: false, contasFalharam: false, appGoogle: null, aoTentar: nada, aoAbrir: nada }
  const lista = renderiza(m.Catalogo, props)
  assert.match(lista, /Abrir Serviço de teste/)
  assert.doesNotMatch(lista, /mercado-capsula/)
  assert.match(renderiza(m.Catalogo, { ...props, aoAbrirGoogle: nada }), /mercado-capsula/)
  const detalhes = { servico: ficha, prazoDias: 90, aoVoltar: nada, aoGerenciar: nada }
  assert.match(renderiza(m.Ficha, detalhes), /Serviço de teste de teste/)
  assert.doesNotMatch(renderiza(m.Ficha, detalhes), /Como conectar|Conectar Serviço|Política de privacidade/)
  assert.match(renderiza(m.Ficha, { ...detalhes, aoConectar: nada }), /Como conectar/)
})

test('Open limpa começa no idioma da sua ponte sem gravar uma escolha', () => {
  aparelho('desktop', { appScheme: 'mexerica-open', suggestedLanguage: 'pt-BR' })
  m.idiomaPref.set(null)
  try {
    assert.equal(m.idiomaAtual(), 'pt-BR')
    assert.equal(m.idiomaPref.get(), null)
    m.idiomaPref.set('fr')
    assert.equal(m.idiomaAtual(), 'fr')
    aparelho('desktop', { suggestedLanguage: 'pt-BR' })
    m.idiomaPref.set(null)
    assert.equal(m.idiomaAtual(), 'en')
  } finally {
    m.idiomaPref.set('pt-BR')
  }
})

test('Contas de IA na Open: permite adicionar só com autorização e não oferece Claude Code', async () => {
  aparelho('desktop', { appScheme: 'mexerica-open' })
  const computer = { id: 'open-fixture' }
  const store = {
    ...observavel, computer, connection: { kind: 'online' }, canManageEngineAccounts: true, isLoopback: true,
    ready: async () => ({ call: async () => ({ accounts: [] }) }),
  }
  const contexto = { computers: [computer], store: () => store }
  efeitos = []
  try {
    renderiza(m.ContasIaPage, { aba: 'contas' }, contexto)
    for (const efeito of efeitos) efeito()
    await new Promise(setImmediate)
  } finally {
    efeitos = undefined
  }
  const autorizado = renderiza(m.ContasIaPage, { aba: 'contas' }, contexto)
  assert.ok(autorizado.includes(pt['contas.adicionar']!))
  assert.match(autorizado, /Codex/)
  assert.doesNotMatch(autorizado, /Claude/)
  store.canManageEngineAccounts = false
  const recusado = renderiza(m.ContasIaPage, { aba: 'contas' }, contexto)
  assert.ok(!recusado.includes(pt['contas.adicionar']!))
  assert.ok(recusado.includes(pt['contas.remotoIndisponivel']!))
})

test('Conta conectada na Open: sem Testar, uso, reserva nem modelos que o Hub recusa', async () => {
  aparelho('desktop', { appScheme: 'mexerica-open' })
  const account = {
    id: 'ac_' + 'a'.repeat(64), label: 'Ensaio Open', backend: 'codex', billing: 'unverified', state: 'connected',
    models: [{ id: 'fixture-model' }], hiddenModelIds: [], revision: 1, origin: 'managed', botIds: [],
  }
  const chamadas: string[] = []
  const computer = { id: 'open-fixture' }
  const store = {
    ...observavel, computer, connection: { kind: 'online' }, canManageEngineAccounts: true, isLoopback: true, bots: new Map(), hostName: 'Fixture', spaceId: null,
    ready: async () => ({ call: async (method: string) => { chamadas.push(method); return { accounts: [account] } } }),
  }
  const contexto = { computers: [computer], store: () => store }
  efeitos = []
  try {
    renderiza(m.ContasIaPage, { aba: 'contas' }, contexto)
    for (const efeito of efeitos) efeito()
    await new Promise(setImmediate)
  } finally {
    efeitos = undefined
  }
  const linha = renderiza(m.ContasIaPage, { aba: 'contas' }, contexto)
  assert.ok(linha.includes('Ensaio Open'))
  assert.ok(!linha.includes(`>${pt['contas.testar']!}<`), 'a Open não oferece um teste que não verifica nada')
  const usos: string[] = []
  const contas = {
    ...observavel, busy: null, loading: false, kindOf: () => 'cli', account: () => account,
    usage: async () => { usos.push('usage'); return { windows: [] } }, load: async () => {},
  }
  chamadas.length = 0
  efeitos = []
  let detalhe = ''
  try {
    detalhe = m.renderToStaticMarkup(m.createElement(m.StoreContext.Provider, { value: store as never },
      m.createElement(m.ContaDetalhe, { store: store as never, contas: contas as never, account: account as never, local: true, onAction: nada, onClose: nada })))
    for (const efeito of efeitos) efeito()
    await new Promise(setImmediate)
  } finally {
    efeitos = undefined
  }
  assert.deepEqual(usos, [])
  assert.deepEqual(chamadas, [])
  assert.ok(!detalhe.includes(pt['contas.modelosTitulo']!), 'sem ocultar modelos')
  assert.ok(!detalhe.includes(pt['contas.uso']!), 'sem uso')
  assert.ok(!detalhe.includes(pt['contas.reserva.titulo']!), 'sem reserva')
  assert.ok(detalhe.includes(pt['contas.botsOpen']!), 'explica qual conta os bots da Open usam')
  assert.ok(!detalhe.includes(pt['contas.botsVazioDetalhe']!), 'não manda escolher a conta numa aba que a Open não mostra')
})

test('Ajustes do bot na Open: mostra todas as abas e abre a pedida, Motor incluído', () => {
  aparelho('desktop', { appScheme: 'mexerica-open' })
  const store = {
    ...observavel, principal: { ...observavel, id: null }, bots: new Map(), connection: { kind: 'online' },
  }
  const render = () => m.renderToStaticMarkup(m.createElement(m.StoreContext.Provider, { value: store as never },
    m.createElement(m.BotSettingsPage, { botId: 'open-fixture', initialSection: 'engine', onClose: nada, onConversation: nada })))
  const open = render()
  assert.match(open, /id="bot-settings-tab-engine"[^>]*aria-selected="true"/)
  for (const aba of ['identity', 'behaviour', 'tools', 'whatsapp', 'voice', 'memory']) assert.match(open, new RegExp(`id="bot-settings-tab-${aba}"`), aba)
  aparelho('desktop')
  assert.match(render(), /id="bot-settings-tab-engine"[^>]*aria-selected="true"/)
})

test('Últimos trabalhos: sem o contrato (Space de bots ou Pessoal) não lista histórico, só o estado "sem recurso"; com o contrato, lê o Space', () => {
  aparelho('desktop')
  const comHub = (hello: Record<string, unknown>, spaceId: string) => {
    const store = { ...loja(hello), bots: new Map(), backgroundEpoch: 0 }
    return renderiza(m.AtividadePage, { openBackground: nada }, { selectedStore: store, store: () => store, computers: [{ id: 'c1', name: 'Teste' }], spaceMirrors: { active: aberto(spaceId), root: () => undefined, current: () => store } })
  }
  for (const space of ['s2', 'p']) {
    const html = comHub({}, space)
    assert.ok(html.includes(pt['fundo.erro.semRecurso']!), `${space}: estado sem recurso`)
    assert.ok(!html.includes(pt['fundo.atividade.lendo']!) && !html.includes(pt['fundo.atividade.titulo']!), `${space}: sem lista nem leitura`)
  }
  const com = comHub({ spaceBackgroundContract: 1 }, 's2')
  assert.ok(!com.includes(pt['fundo.erro.semRecurso']!), 'com o contrato, sem o aviso')
  assert.ok(com.includes(pt['fundo.atividade.titulo']!) || com.includes(pt['fundo.atividade.lendo']!), 'com o contrato, a lista (lendo)')
})
