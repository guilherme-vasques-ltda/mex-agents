import { createHash } from 'node:crypto'
import { app, clipboard, dialog, type BrowserWindow } from 'electron'
import type { ComposioEnrollmentIntent, ComposioEnrollmentStatus } from '../../shared/fork-cloud'
import { officialDesktop } from '../../shared/fork-features'
import { ltr } from '../../shared/bidi'
import { traduzir } from '../../renderer/lib/fork-i18n'
import { officialLoginConfig } from '../environment'
import type { AccountService } from '../fork-account/service'
import { idiomaDoApp } from '../fork-idioma'
import { AccountApi } from './account-api'
import { openEnrollmentSession } from './fork-composio-enrollment-channel'
import { enrollManagedHub } from './fork-composio-enrollment-flow'
import { enrollmentJournal } from './fork-composio-enrollment-journal'
import { enrollmentCustody } from './fork-composio-enrollment-keys'
import { recoverRetiredEnrollment } from './fork-composio-enrollment-recovery'
import { withOfficialEnrollmentChannel } from './fork-official-pairing'
import { capturePrincipal } from './principal'

export async function officialComposioEnrollment(account: AccountService, window: BrowserWindow,
  intent: ComposioEnrollmentIntent, callerCurrent: () => boolean): Promise<ComposioEnrollmentStatus> {
  const adminRoot = officialLoginConfig?.composioAdminRoot, workerRoot = officialLoginConfig?.composioWorkerRoot
  if (!officialDesktop || process.platform !== 'darwin' || !adminRoot || !workerRoot || !callerCurrent()) return 'refused'
  const p = capturePrincipal(account)
  if (!p) return 'refused'
  const current = () => callerCurrent() && !window.isDestroyed() && p.current()
  const principal = { ...p, current }
  const journal = enrollmentJournal(app.getPath('userData'), principal.namespace)
  const api = new AccountApi(principal)
  const recover = () => recoverRetiredEnrollment(api, journal, current)
  try {
    const { computerId } = intent
    if (computerId === undefined) return recover()
    if (intent.kind === 'composioPrepare' && await journal.read()) return 'unknown'
    const custody = await enrollmentCustody(account, principal, computerId, current)
    if (!custody || !current()) return intent.kind === 'composioStatus' ? recover() : await journal.read() ? 'unknown' : 'refused'
    if (intent.kind === 'composioPrepare') {
      const publicKey = await custody.preparePublic()
      if (!current()) return 'refused'
      clipboard.writeText(publicKey)
      return 'prepared'
    }
    const deviceKey = await custody.readPublic()
    if (!current()) return await journal.read() ? 'unknown' : 'refused'
    const { env: environment, deploymentId, manifestHash } = principal.deployment
    const { grantId, hostTransportKey, pairedDeviceKey } = custody
    const result = await enrollManagedHub({
      api, current, journal, recheckKey: custody.readPublic, sign: custody.confirm,
      installed: { adminRoot, workerRoot, environment, deploymentId, manifestHash, owner: p.seal.userId, computerId,
        grantId, hostTransportKey, pairedDeviceKey, deviceKey },
      confirmNative: async (operation, hubKey) => {
        if (!current() || !window.isVisible()) return false
        const idioma = idiomaDoApp()
        const codigo = ltr(createHash('sha256').update(Buffer.from(hubKey, 'base64url')).digest('hex').slice(0, 16).toUpperCase())
        const reply = await dialog.showMessageBox(window, {
          type: 'question', noLink: true, defaultId: 0, cancelId: 0,
          message: traduzir(idioma, operation === 'replace' ? 'nuvem.composio.substituir' : 'nuvem.composio.dialogo'),
          detail: traduzir(idioma, 'nuvem.composio.identidade', { codigo }),
          buttons: [traduzir(idioma, 'navegacao.janela.cancelar'), traduzir(idioma, 'nuvem.composio.confirmar')],
        })
        return reply.response === 1 && current()
      },
      withChannel: (envelope, run) => withOfficialEnrollmentChannel(account, principal, computerId, grantId, current, 120_000,
        async (channel, live) => {
          const session = await openEnrollmentSession(channel, p.seal.userId, p.token, live, { grantId, envelope })
          return session ? run(session) : null
        }),
    }, intent.kind === 'composioStatus' ? 'status' : 'confirm')
    if (intent.kind === 'composioStatus' && result.kind === 'unknown') return await recover() === 'retired' ? 'retired' : 'unknown'
    return result.kind
  } catch {
    if (intent.kind === 'composioStatus') return recover()
    try { return await journal.read() ? 'unknown' : 'refused' }
    catch { return 'unknown' }
  }
}
