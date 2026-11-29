import { isWorkingIn, type Bot, type ReplyOutcome } from '../../../../shared/models.ts'

export type EstadoResposta = 'working' | ReplyOutcome

export interface ItemGaveta {
  chave: string
  session: string | null
  estado: EstadoResposta
  at: number
}

/**
 * As respostas desta conversa nas outras abas: as que rodam primeiro, depois as que terminaram, mais novas antes.
 * A aba aberta fica de fora (o andamento dela já aparece na própria conversa) e uma aba aparece uma vez só.
 */
export function itensDaGaveta(bots: readonly Bot[], chatId: string, abaAberta: string | null, dispensadas: ReadonlySet<string>): ItemGaveta[] {
  const rodando = bots.filter((b) => isWorkingIn(b, chatId)).map((b): ItemGaveta => {
    const session = b.workingSession ?? null
    return { chave: `${chatId}|${session ?? ''}|rodando|${b.startedAt ?? 0}`, session, estado: 'working', at: b.startedAt ?? 0 }
  })
  const terminadas = bots.flatMap((b) => (b.recentReplies ?? []).filter((r) => r.chat === chatId).map((r): ItemGaveta => ({
    chave: `${chatId}|${r.session ?? ''}|${r.at}`, session: r.session, estado: r.outcome, at: r.at,
  }))).filter((item) => !dispensadas.has(item.chave)).sort((a, b) => b.at - a.at)
  const vistas = new Set<string | null>([abaAberta])
  return [...rodando, ...terminadas].filter((item) => {
    if (vistas.has(item.session)) return false
    vistas.add(item.session)
    return true
  })
}

/** O x só age no segundo clique seguido no mesmo item; o primeiro só arma. */
export function cliqueNoX(armado: string | null, chave: string): { armado: string | null; agir: boolean } {
  return armado === chave ? { armado: null, agir: true } : { armado: chave, agir: false }
}
