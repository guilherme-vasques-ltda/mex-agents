import { officialDesktop } from '../../shared/fork-features'
import { officialLoginConfig } from '../environment'
import type { AccountService } from '../fork-account/service'
import { AccountApi } from './account-api'
import { enrollmentCustody } from './fork-composio-enrollment-keys'
import { attestComposioExecutionChannel, readActiveComposioContext } from './fork-composio-execution-channel'
import { withOfficialEnrollmentChannel } from './fork-official-pairing'
import { capturePrincipal } from './principal'

export async function attestOfficialComposioChannel(account: AccountService, computerId: string, localSpaceId: string,
  operationCurrent: () => boolean): Promise<boolean> {
  const adminRoot = officialLoginConfig?.composioAdminRoot, workerRoot = officialLoginConfig?.composioWorkerRoot
  if (!officialDesktop || process.platform !== 'darwin' || !adminRoot || !workerRoot ||
      !localSpaceId || localSpaceId.length > 256 || /[\x00-\x1f\x7f]/.test(localSpaceId) || !operationCurrent()) return false
  const captured = capturePrincipal(account)
  if (!captured) return false
  const binding = account.verifiedDeviceBinding(captured.seal)
  if (!binding) return false
  const current = () => operationCurrent() && captured.current() && account.verifiedDeviceBinding(captured.seal) === binding
  const principal = { ...captured, current }
  try {
    const custody = await enrollmentCustody(account, principal, computerId, current)
    if (!custody || !current()) return false
    const deviceKey = await custody.readPublic()
    if (!current()) return false
    const { env: environment, deploymentId, manifestHash } = principal.deployment
    const { grantId, hostTransportKey, pairedDeviceKey } = custody
    let channelCurrent = () => true
    const api = new AccountApi({ ...principal, current: () => current() && channelCurrent() })
    const active = await readActiveComposioContext(api, { adminRoot, workerRoot, environment, deploymentId, manifestHash,
      owner: principal.seal.userId, computerId, grantId, hostTransportKey, pairedDeviceKey, deviceKey }, current)
    if (!active || !current()) return false
    return (await withOfficialEnrollmentChannel(account, principal, computerId, grantId, current, 30_000, (channel, live, signer) => {
      channelCurrent = () => live() && channel.isOpen
      return attestComposioExecutionChannel({ api, channel, current: live, signer, ...active, localSpaceId })
    })) === true
  } catch { return false }
}
