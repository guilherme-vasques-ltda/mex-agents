// Caixa de leitura real: o app só fala com o Hub (`donnaMailManagerInbox`, `…Threads`, `…Thread`). O Hub fala com a
// conta pela mediação dele; aqui não chega token, ID do provedor nem HTML. Formato inesperado é erro, nunca lista vazia.

import type { Chamador } from './estado.ts'
import type { InboxMessage, InboxStatus, InboxThread, InboxThreadDetail, MailInboxGateway } from './mail-inbox-fixtures.ts'

const CODIGOS = ['invalid_request', 'access_denied', 'not_connected', 'reconnect_required', 'unavailable', 'cursor_invalid'] as const

/** O código fixo que o Hub põe no começo do erro; qualquer outro vira `unavailable`. */
export function codigoDaLeitura(error: unknown): { code: (typeof CODIGOS)[number] } {
  const raw = error instanceof Error ? error.message : String(error)
  const code = CODIGOS.find((c) => raw.replace(/^Error: /, '').startsWith(`${c}:`))
  return { code: code ?? 'unavailable' }
}

const texto = (v: unknown): v is string => typeof v === 'string'
const textoOuNulo = (v: unknown): v is string | null => v === null || typeof v === 'string'

function invalida(): never { throw { code: 'unavailable' } }

export function conferirStatus(raw: unknown): InboxStatus {
  const v = raw as { state?: unknown; mailboxes?: unknown }
  if (v?.state === 'not_connected' || v?.state === 'reconnect_required' || v?.state === 'unavailable') return { state: v.state }
  if (v?.state !== 'ready' || !Array.isArray(v.mailboxes)) invalida()
  const mailboxes = (v.mailboxes as { mailboxId?: unknown; label?: unknown }[]).map((m) => {
    if (!texto(m?.mailboxId) || !texto(m.label)) invalida()
    return { mailboxId: m.mailboxId, label: m.label }
  })
  return { state: 'ready', mailboxes }
}

export function conferirLista(raw: unknown): { threads: InboxThread[]; nextCursor: string | null } {
  const v = raw as { threads?: unknown; nextCursor?: unknown }
  if (!v || !Array.isArray(v.threads) || !textoOuNulo(v.nextCursor)) invalida()
  const threads = (v.threads as Record<string, unknown>[]).map((t) => {
    if (!texto(t?.threadId) || !textoOuNulo(t.subject) || !textoOuNulo(t.lastMessageAt)) invalida()
    return { threadId: t.threadId, subject: t.subject, lastMessageAt: t.lastMessageAt ?? '' }
  })
  return { threads, nextCursor: v.nextCursor as string | null }
}

export function conferirFio(raw: unknown): InboxThreadDetail {
  const v = raw as Record<string, unknown>
  if (!v || !texto(v.threadId) || !textoOuNulo(v.subject) || typeof v.truncated !== 'boolean' || !Array.isArray(v.messages)) invalida()
  let encurtado = v.truncated as boolean
  const messages: InboxMessage[] = (v.messages as Record<string, unknown>[]).map((m) => {
    if (!texto(m?.messageId) || !textoOuNulo(m.fromDisplay) || !textoOuNulo(m.fromDomain) || !textoOuNulo(m.sentAt) || !texto(m.bodyText)) invalida()
    if (m.truncated !== undefined && typeof m.truncated !== 'boolean') invalida()
    if (m.attachments !== undefined && !Array.isArray(m.attachments)) invalida()
    const attachments = ((m.attachments ?? []) as { name?: unknown; mimeType?: unknown }[]).map((a) => {
      if (!texto(a?.name) || !texto(a.mimeType)) invalida()
      return { name: a.name, mimeType: a.mimeType }
    })
    if (m.truncated) encurtado = true
    return { messageId: m.messageId, fromDisplay: m.fromDisplay, fromDomain: m.fromDomain, sentAt: m.sentAt ?? '', bodyText: m.bodyText, attachments }
  })
  return { threadId: v.threadId, subject: v.subject, messages, truncated: encurtado }
}

export class HubMailInboxGateway implements MailInboxGateway {
  readonly #cliente: () => Chamador | null

  constructor(cliente: () => Chamador | null) { this.#cliente = cliente }

  async #chamar(method: string, body: Record<string, unknown>): Promise<unknown> {
    const c = this.#cliente()
    if (!c) throw { code: 'unavailable' }
    try {
      return await c.call(method, body)
    } catch (error) {
      throw codigoDaLeitura(error)
    }
  }

  // O Space vem do cliente: o Hub só aceita o Pessoal e recusa os outros.
  async status(_spaceId: string) { return conferirStatus(await this.#chamar('donnaMailManagerInbox', {})) }

  async listThreads(_spaceId: string, mailboxId: string, cursor?: string) {
    return conferirLista(await this.#chamar('donnaMailManagerThreads', cursor ? { mailboxId, cursor } : { mailboxId }))
  }

  async openThread(_spaceId: string, mailboxId: string, threadId: string) {
    return conferirFio(await this.#chamar('donnaMailManagerThread', { mailboxId, thread: threadId }))
  }
}
