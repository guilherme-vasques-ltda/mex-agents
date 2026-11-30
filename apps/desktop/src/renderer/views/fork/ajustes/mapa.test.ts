// Ajustes: o mapa de grupos de Ajustes (mapa.ts). Cada id de página de antes tem destino; nenhum item some.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { CATALOGOS } from '../../../lib/fork-i18n/index.ts'
import { DESTINOS, GRUPOS, GRUPOS_IDS, GRUPO_AVANCADO, PAGINAS_ANTIGAS, escopoDe, grupoDe, resolverDestino, type Destino, type Grupo, type SettingsPage } from './mapa.ts'

const pt = CATALOGOS['pt-BR'] as Record<string, string>
const ANTIGAS: SettingsPage[] = ['general', 'appearance', 'sidebar', 'conversation', 'memory', 'never-do', 'instructions', 'ai-accounts', 'delegation', 'background', 'activity', 'workplaces', 'computers', 'access', 'voice', 'usage', 'storage', 'updates', 'app-icon']

/** O que o mapa precisa garantir; devolve os defeitos (vazio = íntegro). Os testes rodam o real e cópias estragadas. */
export function problemasDoMapa(grupos: readonly Grupo[], destino: (page: SettingsPage, aba?: string) => Destino): string[] {
  const erros: string[] = []
  for (const page of ANTIGAS) {
    for (const aba of [undefined, 'conta', 'modelo', 'bot', 'contas', 'motores', 'ouvir', 'vivo', 'chaves']) {
      const alvo = destino(page, aba)
      const grupo = grupos.find((g) => g.id === alvo.grupo)
      if (!grupo) { erros.push(`${page}: grupo ${alvo.grupo} não existe`); continue }
      if (alvo.aba === null ? grupo.abas.length > 1 : !grupo.abas.some((a) => a.id === alvo.aba)) erros.push(`${page}/${aba}: aba ${alvo.aba} não existe em ${alvo.grupo}`)
    }
  }
  return erros
}

test('são 8 grupos e Avançado, na ordem da proposta; Avançado por último', () => {
  assert.deepEqual(GRUPOS.map((g) => g.id), ['account', 'general', 'appearance', 'chat', 'bots', 'ai', 'computers', 'help', 'advanced'])
  assert.deepEqual([...GRUPOS_IDS], GRUPOS.map((g) => g.id))
  assert.equal(GRUPOS.at(-1)!.id, GRUPO_AVANCADO)
  assert.equal(GRUPOS.length, 9)
})

test('os 19 ids de antes têm destino existente, com ou sem a aba antiga', () => {
  assert.deepEqual([...PAGINAS_ANTIGAS].sort(), [...ANTIGAS].sort(), 'a lista de ids antigos é a de hoje')
  assert.deepEqual(problemasDoMapa(GRUPOS, (p, a) => DESTINOS[p](a)), [])
})

test('nenhum item atual some: cada página de antes cai no grupo da proposta', () => {
  const g = (p: SettingsPage, aba?: string) => { const d = resolverDestino(p, aba); return `${d.grupo}/${d.aba ?? ''}${d.sub ? `/${d.sub}` : ''}` }
  assert.deepEqual(
    Object.fromEntries(ANTIGAS.map((p) => [p, g(p)])),
    {
      general: 'general/', appearance: 'appearance/tema', sidebar: 'appearance/barra', conversation: 'chat/conversa', memory: 'bots/memoria', 'never-do': 'bots/nunca', instructions: 'bots/instrucoes',
      'ai-accounts': 'ai/contas', delegation: 'advanced/bots', background: 'advanced/bots', activity: 'advanced/bots', workplaces: 'advanced/computador',
      computers: 'computers/computadores', access: 'computers/acesso', 'app-icon': 'appearance/icone', voice: 'chat/ouvir', usage: 'ai/uso/conta', storage: 'advanced/computador', updates: 'help/',
    },
  )
  // As abas antigas.
  assert.equal(g('ai-accounts', 'motores'), 'ai/motores')
  assert.equal(g('voice', 'vivo'), 'chat/vivo')
  assert.equal(g('voice', 'chaves'), 'ai/chaves')
  assert.equal(g('usage', 'modelo'), 'ai/uso/modelo')
  assert.equal(g('usage', 'bot'), 'ai/uso/bot')
  assert.equal(g('usage', 'nao-existe'), 'ai/uso/conta')
})

test('migração: ids novos de grupo também abrem; id desconhecido cai em Geral', () => {
  assert.equal(resolverDestino('bots').grupo, 'bots')
  assert.equal(resolverDestino('bots').aba, 'autonomia')
  assert.equal(resolverDestino('advanced', 'aparencia').aba, 'aparencia')
  assert.equal(resolverDestino('advanced', 'nada').aba, 'bots')
  assert.equal(resolverDestino('nao-existe').grupo, 'general')
})

test('mutação: o teste de integridade pega um destino que aponta para o vazio ou para um grupo sem a aba', () => {
  assert.notDeepEqual(problemasDoMapa(GRUPOS, (p, a) => p === 'memory' ? { grupo: 'bots', aba: 'sumiu', sub: null } : DESTINOS[p](a)), [])
  assert.notDeepEqual(problemasDoMapa(GRUPOS, (p, a) => p === 'storage' ? { grupo: 'nao-existe' as never, aba: null, sub: null } : DESTINOS[p](a)), [])
  // Uma aba tirada do grupo deixa o id antigo sem destino.
  const semNunca = GRUPOS.map((g) => g.id === 'bots' ? { ...g, abas: g.abas.filter((a) => a.id !== 'nunca') } : g)
  assert.ok(problemasDoMapa(semNunca, (p, a) => DESTINOS[p](a)).some((e) => e.startsWith('never-do')))
})

test('abas de um grupo têm ids únicos e rótulos no catálogo; cada grupo tem nome e ícone', () => {
  for (const grupo of GRUPOS) {
    assert.equal(new Set(grupo.abas.map((a) => a.id)).size, grupo.abas.length, grupo.id)
    assert.ok(pt[grupo.chave], `${grupo.id}: ${grupo.chave}`)
    if (grupo.curta) assert.ok(pt[grupo.curta])
    assert.ok(grupo.icon)
    for (const aba of grupo.abas) assert.ok(pt[aba.chave], `${grupo.id}/${aba.id}: ${aba.chave}`)
  }
})

test('o chip de escopo: o do grupo; em Avançado, o da aba', () => {
  assert.equal(escopoDe(grupoDe('bots'), 'memoria'), 'space')
  assert.equal(escopoDe(grupoDe('advanced'), 'computador'), 'computador')
  assert.equal(escopoDe(grupoDe('advanced'), 'conversa'), 'aparelho')
  assert.equal(escopoDe(grupoDe('appearance'), 'tema'), 'aparelho')
})

// ---- Textos: os 6 idiomas, nenhuma chave crua ----

const IDIOMAS = ['pt-BR', 'en', 'es', 'fr', 'zh-CN', 'ar-AE'] as const
const NOVAS = ['ajustes.grupo.conta', 'ajustes.grupo.conversasVoz', 'ajustes.grupo.botsAgem', 'ajustes.grupo.contasUso', 'ajustes.grupo.ajuda', 'ajustes.grupo.avancado',
  'ajustes.aparencia.tema', 'ajustes.aba.uso', 'ajustes.aba.avancado.bots', 'ajustes.aba.avancado.conversa', 'ajustes.aba.avancado.aparencia', 'ajustes.aba.avancado.computador',
  'ajustes.escopo.conta', 'ajustes.escopo.space', 'ajustes.escopo.aparelho', 'ajustes.escopo.computador', 'ajustes.semCapacidade', 'ajustes.ajuda.espacoUsado', 'ajustes.ajuda.espacoUsadoDetalhe', 'ajustes.contas.removerAviso'] as const

test('todo rótulo do mapa e toda chave nova existe, preenchida e traduzida, nos 6 idiomas (nenhuma chave crua)', () => {
  const chaves = new Set<string>(NOVAS)
  for (const g of GRUPOS) { chaves.add(g.chave); if (g.curta) chaves.add(g.curta); for (const a of g.abas) chaves.add(a.chave) }
  for (const idioma of IDIOMAS) {
    const catalogo = CATALOGOS[idioma] as Record<string, string>
    for (const chave of chaves) {
      const texto = catalogo[chave]
      assert.ok(texto && texto.trim(), `${idioma}: ${chave} sem texto`)
      assert.notEqual(texto, chave, `${idioma}: ${chave} é a chave crua`)
      assert.doesNotMatch(texto, /^[a-z]+(\.[A-Za-z]+)+$/, `${idioma}: ${chave} parece chave crua`)
    }
    // Os espaços reservados voltam intactos em cada idioma.
    assert.match(catalogo['ajustes.escopo.space']!, /\{nome\}/, idioma)
    assert.match(catalogo['ajustes.escopo.computador']!, /\{nome\}/, idioma)
  }
})

test('os nomes novos são traduzidos: fora do pt-BR nenhum nome de grupo repete o texto em português', () => {
  const pt = CATALOGOS['pt-BR'] as Record<string, string>
  for (const idioma of IDIOMAS.filter((i) => i !== 'pt-BR')) {
    const catalogo = CATALOGOS[idioma] as Record<string, string>
    for (const chave of ['ajustes.grupo.conta', 'ajustes.grupo.conversasVoz', 'ajustes.grupo.botsAgem', 'ajustes.grupo.contasUso', 'ajustes.grupo.ajuda', 'ajustes.grupo.avancado', 'ajustes.pagina.botDeFundo', 'ajustes.pagina.atividade', 'ajustes.semCapacidade']) {
      assert.notEqual(catalogo[chave], pt[chave], `${idioma}: ${chave}`)
    }
  }
})

test('renomeações: "Bot de fundo" vira "Trabalhos automáticos" e "Atividade" vira "Últimos trabalhos", sem sobrar o nome antigo', () => {
  const ANTIGOS: Record<(typeof IDIOMAS)[number], RegExp> = {
    'pt-BR': /Bot de fundo|Atividade\b/, en: /Background bot|\bActivity\b/, es: /Bot de fondo|Actividad\b/, fr: /Bot d.arrière-plan|Activité\b/, 'zh-CN': /后台机器人|活动/, 'ar-AE': /بوت الخلفية|روبوت الخلفية|النشاط/,
  }
  for (const idioma of IDIOMAS) {
    const catalogo = CATALOGOS[idioma] as Record<string, string>
    for (const chave of ['ajustes.pagina.botDeFundo', 'ajustes.pagina.atividade', 'fundo.erro.semRecurso', 'fundo.atividade.abrirFundo', 'fundo.atividade.resumoDia', 'fundo.atividade.motivo.account_disconnected', 'fundo.verAtividade', 'memoria.modelo.indisponivel']) {
      assert.doesNotMatch(catalogo[chave]!, ANTIGOS[idioma], `${idioma}: ${chave} ainda usa o nome antigo`)
    }
  }
  const pt = CATALOGOS['pt-BR'] as Record<string, string>
  assert.equal(pt['ajustes.pagina.botDeFundo'], 'Trabalhos automáticos')
  assert.equal(pt['ajustes.pagina.atividade'], 'Últimos trabalhos')
})
