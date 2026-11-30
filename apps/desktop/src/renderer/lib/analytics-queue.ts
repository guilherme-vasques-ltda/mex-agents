// Modified from Codync v2.20.3 (Apache-2.0, github.com/leepokai/Codync); see MODIFICACOES.md.
import type { AnalyticsEvent } from '@shared/analytics'

export type AnalyticsSender = (event: AnalyticsEvent) => Promise<void>

/** Guarda os eventos até o Hub responder e os entrega na ordem; quem decide o que sai é o Hub. */
export class AnalyticsQueue {
  private pending: AnalyticsEvent[] = []
  private sender: AnalyticsSender | null = null
  private sending = false
  private readonly limit: number

  constructor(limit = 100) {
    this.limit = limit
  }

  track(event: AnalyticsEvent) {
    this.pending.push(event)
    if (this.pending.length > this.limit) this.pending.splice(0, this.pending.length - this.limit)
    void this.drain()
  }

  connect(sender: AnalyticsSender | null) {
    this.sender = sender
    void this.drain()
  }

  private async drain() {
    if (this.sending) return
    this.sending = true
    try {
      while (this.sender && this.pending.length > 0) {
        const sender = this.sender
        const event = this.pending[0]
        try {
          await sender(event)
        } catch {
          if (this.sender === sender) this.sender = null
          continue
        }
        const index = this.pending.indexOf(event)
        if (index >= 0) this.pending.splice(index, 1)
      }
    } finally {
      this.sending = false
    }
  }
}
