import type { Tradutor } from '../../lib/fork-i18n/estado'

// Textos em conversa.aprovacao.* (lib/fork-i18n/<idioma>/conversa/aprovacao.ts).
type Pedido = 'clique' | 'captura' | 'memoria' | 'comando' | 'arquivos' | 'web' | 'leitura' | 'ferramenta'

const pedido = (toolKind?: string): Pedido => {
  switch (toolKind) {
    case 'mac_local_screen_click':
      return 'clique'
    case 'mac_local_screen_action':
      return 'captura'
    case 'mcp_memory':
      return 'memoria'
    case 'execute':
    case 'open_local_command':
      return 'comando'
    case 'edit':
    case 'delete':
    case 'move':
      return 'arquivos'
    case 'fetch':
      return 'web'
    case 'read':
    case 'search':
      return 'leitura'
    default:
      return 'ferramenta'
  }
}

/** Texto de apresentação; o nome do servidor não comprova sua origem. */
export const permissionHeadline = (t: Tradutor, toolKind?: string) => t(`conversa.aprovacao.pedido.${pedido(toolKind)}`)

const ACOES = ['mcp_memory', 'execute', 'edit', 'delete', 'move', 'fetch', 'read', 'search'] as const
type Acao = (typeof ACOES)[number]
const ehAcao = (k: string | undefined): k is Acao => (ACOES as readonly string[]).includes(k ?? '')

export const actionLabel = (t: Tradutor, toolKind?: string) => {
  if (toolKind === 'mac_local_screen_click') return t('conversa.aprovacao.acao.clique')
  if (toolKind === 'mac_local_screen_action') return t('conversa.aprovacao.acao.captura')
  const kind = toolKind === 'open_local_command' ? 'execute' : toolKind
  return t(ehAcao(kind) ? `conversa.aprovacao.acao.${kind}` : 'conversa.aprovacao.acao.ferramenta')
}

export function permissionDetail(t: Tradutor, toolKind: string | undefined, title: string | undefined) {
  if (toolKind !== 'mcp_memory' || !title) return title ?? ''
  const technicalName = title.replace(/^Autorizar /, '').replace(/: memory$/, '')
  return technicalName.startsWith('mcp.') ? t('conversa.aprovacao.nomeTecnico', { nome: technicalName }) : ''
}

export const clickPermissionNote = (t: Tradutor, toolKind?: string) => toolKind === 'mac_local_screen_click'
  ? t('conversa.aprovacao.notaClique')
  : ''

export const capturePermissionNote = (t: Tradutor, toolKind?: string) => toolKind === 'mac_local_screen_action'
  ? t('conversa.aprovacao.notaCaptura')
  : ''

export const memoryPermissionNote = (t: Tradutor, toolKind?: string) => toolKind === 'mcp_memory'
  ? t('conversa.aprovacao.notaMemoria')
  : ''

const ACESSO = { computer: 'computador', browser: 'navegador', folder: 'pasta' } as const

/** O que o acesso pedido muda; sem `access` válido, nada. */
export const accessNote = (t: Tradutor, access?: { kind: string }) => {
  const chave = access ? ACESSO[access.kind as keyof typeof ACESSO] : undefined
  return chave ? t(`conversa.aprovacao.acesso.${chave}`) : ''
}

/** Com autor, a frase inteira vem do catálogo ("{autor} quer rodar um comando"), sem montar pedaços. */
export function permissionTitle(t: Tradutor, toolKind: string | undefined, author: string | null | undefined) {
  return author ? t(`conversa.aprovacao.pedidoDe.${pedido(toolKind)}`, { autor: author }) : permissionHeadline(t, toolKind)
}
