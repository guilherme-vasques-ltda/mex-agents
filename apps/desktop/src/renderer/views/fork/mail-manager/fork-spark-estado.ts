import { Observable } from '../../../lib/observable.ts'

type PonteSpark = typeof window.codync.spark

export class EstadoSparkCli extends Observable {
  version: string | null = null
  opening = false
  failed = false
  readonly #ponte: () => PonteSpark

  constructor(ponte: () => PonteSpark = () => window.codync?.spark) {
    super()
    this.#ponte = ponte
  }

  async ler(signal: AbortSignal) {
    let version: string | null = null
    try {
      version = await this.#ponte()?.version() ?? null
    } catch {
      version = null
    }
    if (signal.aborted) return
    this.version = version
    this.changed()
  }

  async abrir() {
    if (!this.version || this.opening) return
    this.opening = true
    this.failed = false
    this.changed()
    try {
      this.failed = !(await this.#ponte()?.openDesktop())
    } catch {
      this.failed = true
    } finally {
      this.opening = false
      this.changed()
    }
  }
}
