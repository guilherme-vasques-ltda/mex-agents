// Modified from Codync v2.20.3 (Apache-2.0, github.com/leepokai/Codync); see MODIFICACOES.md.
import { errorReport, type ErrorReport } from '../shared/error-report.ts'
import type { HostController } from './host-controller'

type Host = Pick<HostController, 'call'>

/** Leva um erro ao Hub deste computador; o Hub decide o que sai e corta a mensagem. Nunca lança. */
export function reportToHost(host: Host, report: ErrorReport) {
  Promise.resolve()
    .then(() => host.call('reportError', report, 10_000))
    .catch(() => {})
}

/** Um relatório vindo do renderer pelo IPC, só com um processo conhecido. */
export function rendererReport(report: unknown): ErrorReport | null {
  if (typeof report !== 'object' || report === null) return null
  const processo = (report as ErrorReport).process
  return processo === 'desktop-main' || processo === 'desktop-renderer' ? (report as ErrorReport) : null
}

/** Erros do processo principal; a rejeição sem tratamento só é registrada e o processo segue vivo. */
export function registerErrorReports(host: Host) {
  process.on('uncaughtExceptionMonitor', (error) => reportToHost(host, errorReport(error, 'desktop-main', 'uncaught')))
  process.on('unhandledRejection', (reason) => {
    console.error('Unhandled rejection in the main process:', reason)
    reportToHost(host, errorReport(reason, 'desktop-main', 'unhandledrejection'))
  })
}
