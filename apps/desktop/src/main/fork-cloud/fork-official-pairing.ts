import { officialDesktop } from '../../shared/fork-features'
import type { AccountService } from '../fork-account/service'
import { AccountApi } from './account-api'
import type { Channel } from './channel'
import { b64url, unb64url, type DeviceSigner } from './crypto'
import { deviceSigner } from './device-keys'
import { authenticateEnrollmentChannel } from './fork-composio-enrollment-channel'
import { readPin } from './pins'
import type { Principal } from './principal'
import { RelayLink } from './relay-socket'

/** Ponto interno da cerimônia A2, após o recibo do pin estar confirmado. Não é IPC. */
export async function bindOfficialPairing(account: AccountService, principal: Principal, computerId: string, grantId: string, operationCurrent: () => boolean): Promise<boolean> {
  return (await withOfficialEnrollmentChannel(account, principal, computerId, grantId, operationCurrent, 25_000,
    async (channel, live) => (await authenticateEnrollmentChannel(channel, principal.seal.userId, principal.token, live, grantId))?.authorized() === true)) === true
}

export async function withOfficialEnrollmentChannel<T>(account: AccountService, principal: Principal, computerId: string,
  grantId: string, operationCurrent: () => boolean, timeout: number, run: (channel: Channel, live: () => boolean, signer: DeviceSigner) => Promise<T>): Promise<T | null> {
  if (!officialDesktop || !operationCurrent() || !principal.current()) return null
  const same = account.verifiedDeviceBinding(principal.seal)
  if (!same) return null
  const current = () => operationCurrent() && principal.current() && account.verifiedDeviceBinding(principal.seal) === same
  try {
    const pin = await readPin(principal, computerId)
    if (!current() || pin?.officialA2 !== true || pin.grantId !== grantId) return null
    const hostSignPub = unb64url(pin.signKey, 32)
    if (!hostSignPub) return null
    const signer = await deviceSigner(principal, 'read')
    if (!current() || b64url(signer.publicKey) !== same.deviceKey) return null
    if ((await new AccountApi(principal).execute({ kind: 'health' })).kind !== 'ok' || !current()) return null
    return await new Promise<T | null>(resolve => {
      let ended = false, attempted = false
      const live = () => !ended && current()
      const finish = (result: T | null) => {
        if (ended) return
        ended = true
        clearTimeout(deadline)
        account.off('epoch', changed)
        link.stop()
        resolve(result)
      }
      const changed = () => { if (!live()) finish(null) }
      const link = new RelayLink({
        cloudURL: principal.deployment.origin, computerId, hostSignPub, signer, isAuthorized: live,
        onState: state => { if (state.kind === 'stopped' || state.kind === 'retrying') finish(null) },
        onChannel: channel => {
          if (!channel || attempted || !live()) { if (attempted || channel) finish(null); return }
          attempted = true
          void run(channel, live, signer).then(result => finish(live() ? result : null), () => finish(null))
        },
      })
      const deadline = setTimeout(() => finish(null), timeout)
      account.on('epoch', changed)
      if (live()) link.start()
      else finish(null)
    })
  } catch { return null }
}
