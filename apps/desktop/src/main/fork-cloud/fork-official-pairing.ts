import { officialDesktop } from '../../shared/fork-features'
import type { AccountService } from '../fork-account/service'
import { AccountApi } from './account-api'
import { b64url, unb64url } from './crypto'
import { deviceSigner } from './device-keys'
import { authenticateEnrollmentChannel } from './fork-composio-enrollment-channel'
import { readPin } from './pins'
import type { Principal } from './principal'
import { RelayLink } from './relay-socket'

/** Ponto interno da cerimônia A2, após o recibo do pin estar confirmado. Não é IPC. */
export async function bindOfficialPairing(account: AccountService, principal: Principal, computerId: string, grantId: string, operationCurrent: () => boolean): Promise<boolean> {
  if (!officialDesktop || !operationCurrent() || !principal.current()) return false
  const same = account.verifiedDeviceBinding(principal.seal)
  if (!same) return false
  const current = () => operationCurrent() && principal.current() && account.verifiedDeviceBinding(principal.seal) === same
  try {
    const pin = await readPin(principal, computerId)
    if (!current() || pin?.officialA2 !== true || pin.grantId !== grantId) return false
    const hostSignPub = unb64url(pin.signKey, 32)
    if (!hostSignPub) return false
    const signer = await deviceSigner(principal, 'read')
    if (!current() || b64url(signer.publicKey) !== same.deviceKey) return false
    if ((await new AccountApi(principal).execute({ kind: 'health' })).kind !== 'ok' || !current()) return false
    return await new Promise<boolean>(resolve => {
      let ended = false, attempted = false
      const live = () => !ended && current()
      const finish = (success: boolean) => {
        if (ended) return
        ended = true
        clearTimeout(deadline)
        account.off('epoch', changed)
        link.stop()
        resolve(success)
      }
      const changed = () => { if (!live()) finish(false) }
      const link = new RelayLink({
        cloudURL: principal.deployment.origin, computerId, hostSignPub, signer, isAuthorized: live,
        onState: state => { if (state.kind === 'stopped' || state.kind === 'retrying') finish(false) },
        onChannel: channel => {
          if (!channel || attempted || !live()) { if (attempted || channel) finish(false); return }
          attempted = true
          void authenticateEnrollmentChannel(channel, principal.seal.userId, principal.token, live, grantId)
            .then(session => finish(session?.authorized() === true), () => finish(false))
        },
      })
      const deadline = setTimeout(() => finish(false), 25_000)
      account.on('epoch', changed)
      if (live()) link.start()
      else finish(false)
    })
  } catch { return false }
}
