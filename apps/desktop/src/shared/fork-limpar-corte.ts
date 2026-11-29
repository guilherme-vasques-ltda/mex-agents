import type { Entry } from './models.ts'

/** O corte do /clear vale só para a aba principal: as entradas de outras abas ficam, mesmo com `seq` até o corte. */
export function restoDepoisDoCorte(entradas: Entry[], conversa: string, corte: number): Entry[] {
  return entradas.filter((e) => e.seq > corte || (e.sessionId !== undefined && e.sessionId !== conversa))
}
