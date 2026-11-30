// Ajustes (fatia 1 da reorganização dos Ajustes; docs/propostas/ajustes-reorganizacao-20261117/README.md): o mapa
// de grupos. Sem DOM nem React. São 8 grupos e "Avançado"; cada grupo tem abas (as partes que antes eram páginas).
// Os 18 ids de página de antes (`SettingsPage`) continuam valendo como apelidos: `resolverDestino` leva cada um
// ao grupo e à aba novos, e os mais de 20 chamadores de `settingsScreen.show(página, aba)` não mudam.
import type { ChaveTexto } from '../../../lib/fork-i18n/index.ts'

/** Os ids de página de antes da reorganização; hoje são só apelidos de (grupo, aba). */
export type SettingsPage = 'general' | 'appearance' | 'sidebar' | 'conversation' | 'memory' | 'never-do' | 'instructions' | 'ai-accounts' | 'delegation' | 'background' | 'activity' | 'workplaces' | 'computers' | 'access' | 'voice' | 'usage' | 'storage' | 'updates' | 'app-icon'

export const GRUPOS_IDS = ['account', 'general', 'appearance', 'chat', 'bots', 'ai', 'computers', 'help', 'advanced'] as const
export type GrupoId = (typeof GRUPOS_IDS)[number]

/** A quem vale a página (o chip do cabeçalho): a conta, o Space ativo, este aparelho ou o computador do Space. */
export type Escopo = 'conta' | 'space' | 'aparelho' | 'computador'

/** D454: o rótulo é a chave do catálogo; quem desenha traduz. */
export interface Aba { id: string; chave: ChaveTexto; /** Quando a aba vale a outro escopo que o do grupo (Avançado). */ escopo?: Escopo }

export interface Grupo {
  id: GrupoId
  chave: ChaveTexto
  /** O nome curto na lista, quando o título é longo. */
  curta?: ChaveTexto
  icon: string
  escopo: Escopo
  abas: readonly Aba[]
}

/** Na ordem da lista. "Avançado" é o último e vem depois de um traço (`GRUPO_AVANCADO`). */
export const GRUPOS: readonly Grupo[] = [
  { id: 'account', chave: 'ajustes.grupo.conta', icon: 'person.crop.circle', escopo: 'conta', abas: [] },
  { id: 'general', chave: 'ajustes.pagina.geral', icon: 'gearshape', escopo: 'aparelho', abas: [] },
  {
    id: 'appearance', chave: 'ajustes.pagina.aparencia', icon: 'paintpalette', escopo: 'aparelho',
    abas: [{ id: 'tema', chave: 'ajustes.aparencia.tema' }, { id: 'barra', chave: 'ajustes.pagina.barraLateral' }, { id: 'icone', chave: 'aparencia.icone.pagina' }],
  },
  {
    id: 'chat', chave: 'ajustes.grupo.conversasVoz', icon: 'bubble.left.and.bubble.right', escopo: 'aparelho',
    abas: [{ id: 'conversa', chave: 'ajustes.pagina.conversa' }, { id: 'ouvir', chave: 'ajustes.aba.ouvir' }, { id: 'vivo', chave: 'ajustes.aba.vivo' }],
  },
  {
    id: 'bots', chave: 'ajustes.grupo.botsAgem', icon: 'brain', escopo: 'space',
    abas: [{ id: 'autonomia', chave: 'ajustes.autonomia.titulo' }, { id: 'memoria', chave: 'memoria.pagina' }, { id: 'nunca', chave: 'nuncaFazer.pagina' }, { id: 'instrucoes', chave: 'instrucoes.pagina' }],
  },
  {
    id: 'ai', chave: 'ajustes.grupo.contasUso', icon: 'key', escopo: 'space',
    abas: [{ id: 'contas', chave: 'ajustes.aba.contas' }, { id: 'motores', chave: 'ajustes.aba.motores' }, { id: 'uso', chave: 'ajustes.aba.uso' }, { id: 'chaves', chave: 'ajustes.aba.chaves' }],
  },
  {
    id: 'computers', chave: 'ajustes.pagina.computadores', curta: 'ajustes.pagina.computadoresCurto', icon: 'desktopcomputer', escopo: 'computador',
    abas: [{ id: 'computadores', chave: 'ajustes.pagina.computadores' }, { id: 'acesso', chave: 'ajustes.pagina.acesso' }],
  },
  { id: 'help', chave: 'ajustes.grupo.ajuda', icon: 'info.circle', escopo: 'aparelho', abas: [] },
  {
    id: 'advanced', chave: 'ajustes.grupo.avancado', icon: 'wrench.and.screwdriver', escopo: 'space',
    abas: [
      { id: 'bots', chave: 'ajustes.aba.avancado.bots', escopo: 'space' }, { id: 'conversa', chave: 'ajustes.aba.avancado.conversa', escopo: 'aparelho' },
      { id: 'aparencia', chave: 'ajustes.aba.avancado.aparencia', escopo: 'aparelho' }, { id: 'computador', chave: 'ajustes.aba.avancado.computador', escopo: 'computador' },
    ],
  },
]

export const GRUPO_AVANCADO: GrupoId = 'advanced'

/** O escopo mostrado no chip: o da aba, senão o do grupo. */
export const escopoDe = (grupo: Grupo, aba: string | null): Escopo => grupo.abas.find((a) => a.id === aba)?.escopo ?? grupo.escopo

export const grupoDe = (id: GrupoId): Grupo => GRUPOS.find((g) => g.id === id)!

/** O sub-seletor do Uso (antes eram abas do cabeçalho): `abaDoUso` em fork/custo/modelo.ts. */
export type SubAba = string | null

export interface Destino { grupo: GrupoId; aba: string | null; sub: SubAba }

const d = (grupo: GrupoId, aba: string | null = null, sub: SubAba = null): Destino => ({ grupo, aba, sub })

/** Cada id antigo, e a aba antiga quando ele tinha, para o grupo e a aba novos. Toda página de antes tem destino. */
export const DESTINOS: Record<SettingsPage, (aba?: string) => Destino> = {
  general: () => d('general'),
  appearance: () => d('appearance', 'tema'),
  sidebar: () => d('appearance', 'barra'),
  'app-icon': () => d('appearance', 'icone'),
  conversation: () => d('chat', 'conversa'),
  voice: (aba) => aba === 'chaves' ? d('ai', 'chaves') : d('chat', aba === 'vivo' ? 'vivo' : 'ouvir'),
  memory: () => d('bots', 'memoria'),
  'never-do': () => d('bots', 'nunca'),
  instructions: () => d('bots', 'instrucoes'),
  'ai-accounts': (aba) => d('ai', aba === 'motores' ? 'motores' : 'contas'),
  usage: (aba) => d('ai', 'uso', aba === 'modelo' || aba === 'bot' ? aba : 'conta'),
  delegation: () => d('advanced', 'bots'),
  background: () => d('advanced', 'bots'),
  activity: () => d('advanced', 'bots'),
  workplaces: () => d('advanced', 'computador'),
  storage: () => d('advanced', 'computador'),
  computers: () => d('computers', 'computadores'),
  access: () => d('computers', 'acesso'),
  updates: () => d('help'),
}

export const PAGINAS_ANTIGAS = Object.keys(DESTINOS) as SettingsPage[]

/** O destino de um id antigo (e da aba antiga), ou de um grupo e aba novos. Desconhecido cai em Geral. */
export function resolverDestino(page: string, aba?: string): Destino {
  const doGrupo = GRUPOS.find((g) => g.id === page)
  if (doGrupo?.abas.some((a) => a.id === aba)) return d(doGrupo.id, aba!)
  if ((PAGINAS_ANTIGAS as string[]).includes(page)) return DESTINOS[page as SettingsPage](aba)
  const grupo = GRUPOS.find((g) => g.id === page)
  if (!grupo) return d('general')
  return d(grupo.id, grupo.abas.some((a) => a.id === aba) ? aba! : (grupo.abas[0]?.id ?? null))
}
