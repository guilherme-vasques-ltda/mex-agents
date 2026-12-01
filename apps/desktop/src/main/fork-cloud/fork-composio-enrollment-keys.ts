import { createHash, sign } from 'node:crypto'
import { officialDesktop } from '../../shared/fork-features'
import { deviceIdentity } from '../fork-account/device-key'
import type { AccountService } from '../fork-account/service'
import { enrollmentDeviceTranscript, type verifyEnrollmentChallenge } from './fork-composio-enrollment-proof'
import { b64url, unb64url } from './crypto'
import { deviceSigner } from './device-keys'
import { readPin } from './pins'
import type { Principal } from './principal'

export async function enrollmentCustody(account: AccountService, principal: Principal, computerId: string, current: () => boolean) {
  const binding = account.verifiedDeviceBinding(principal.seal)
  const live = () => current() && principal.current() && account.verifiedDeviceBinding(principal.seal) === binding
  if (!officialDesktop || !binding || !live() || !unb64url(computerId, 16)) return null
  const pin = await readPin(principal, computerId)
  if (!live() || pin?.officialA2 !== true || pin.computerId !== computerId || !pin.grantId) return null
  const signer = await deviceSigner(principal, 'read')
  if (!live() || b64url(signer.publicKey) !== binding.deviceKey) return null
  const pairedDeviceKey = binding.deviceKey, grantId = pin.grantId, hostTransportKey = pin.signKey
  const namespace = createHash('sha256').update(JSON.stringify(['composio-enrollment-v1', principal.namespace, computerId, grantId, pairedDeviceKey])).digest('hex')
  const scope = principal.deployment
  const identity = async (mode: 'read' | 'sign' | 'register') => {
    const exactPin = await readPin(principal, computerId)
    if (!live() || exactPin?.officialA2 !== true || exactPin.grantId !== grantId || exactPin.signKey !== hostTransportKey) throw new Error('enrollment_pairing_changed')
    const key = await deviceIdentity(namespace, live, mode, scope)
    if (!live() || key.publicKey === pairedDeviceKey || key.publicKey === hostTransportKey) throw new Error('enrollment_key_unavailable')
    return key
  }
  return {
    pairedDeviceKey, grantId, hostTransportKey,
    readPublic: async () => (await identity('read')).publicKey,
    preparePublic: async () => (await identity('register')).publicKey,
    confirm: async (challenge: NonNullable<ReturnType<typeof verifyEnrollmentChallenge>>) => {
      const message = enrollmentDeviceTranscript(challenge)
      if (!message || !live() || Date.now() >= challenge.expiresAt) throw new Error('enrollment_expired')
      const key = await identity('sign')
      if (!live() || Date.now() >= challenge.expiresAt || challenge.deviceKey !== key.publicKey) throw new Error('enrollment_key_unavailable')
      return b64url(sign(null, message, key.key))
    },
  }
}
