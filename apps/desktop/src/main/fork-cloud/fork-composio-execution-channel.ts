import { parseComposioSpaceProof } from './fork-composio-space-proof.ts'
import type { AccountApi, AccountResult, ComposioExecutionChallenge } from './account-api.ts'
import type { Channel } from './channel.ts'
import { b64url, unb64url, type DeviceSigner } from './crypto.ts'
import { verifyEnrollmentContext, type EnrollmentInstallation } from './fork-composio-enrollment-proof.ts'

type VerifiedContext = NonNullable<ReturnType<typeof verifyEnrollmentContext>>
const attestationFields = ['kind', 'environment', 'ownerRef', 'deploymentId', 'manifestHash', 'computerId', 'grantId',
  'hostTransportKey', 'hubKey', 'hubGeneration', 'pairedDeviceKey', 'anchorGeneration', 'pairingGeneration',
  'localSpaceKey', 'spaceId', 'challenge', 'credentialDigest', 'issuedAt', 'expiresAt', 'signature'] as const
type Run = {
  api: Pick<AccountApi, 'execute'>
  channel: Pick<Channel, 'call' | 'isOpen'>
  current: () => boolean
  signer: DeviceSigner
  context: VerifiedContext
  hubGeneration: number
  localSpaceId: string
}

function parseChallenge(value: unknown, context: VerifiedContext, hubGeneration: number, now: number): ComposioExecutionChallenge | null {
  if (!value || typeof value !== 'object' || Array.isArray(value) || Object.keys(value).length !== 5) return null
  const { challenge, localSpaceKey, hubKey, hubGeneration: generation, deadline } = value as Record<string, unknown>
  if (typeof challenge !== 'string' || !unb64url(challenge, 32) ||
      typeof localSpaceKey !== 'string' || !unb64url(localSpaceKey, 32) ||
      hubKey !== context.hubKey || generation !== hubGeneration || typeof deadline !== 'number' ||
      !Number.isSafeInteger(deadline) || deadline <= now || deadline > Math.min(now + 30_000, context.expiresAt)) return null
  return { challenge, localSpaceKey, hubKey: context.hubKey, hubGeneration, deadline }
}

export async function readActiveComposioContext(api: Pick<AccountApi, 'execute'>, installed: EnrollmentInstallation, current: () => boolean) {
  if (!current() || (await api.execute({ kind: 'health' })).kind !== 'ok' || !current()) return null
  const reply = await api.execute({ kind: 'composioEnrollmentContext' })
  if (reply.kind !== 'ok' || !current() || Object.keys(reply.value).length !== 2) return null
  const context = verifyEnrollmentContext(reply.value.context, installed, Date.now())
  const state = reply.value.state
  if (!context || !state || typeof state !== 'object' || Array.isArray(state) || Object.keys(state).length !== 3) return null
  const { kind, hubKey, hubGeneration } = state as Record<string, unknown>
  if (kind !== 'active' || hubKey !== context.hubKey || typeof hubGeneration !== 'number' ||
      !Number.isSafeInteger(hubGeneration) || hubGeneration <= 0) return null
  return { context, hubGeneration }
}

function attestation(response: AccountResult, expected: ComposioExecutionChallenge, kind: 'channel' | 'space',
  challenge: string): Record<string, unknown> | null {
  if (response.kind !== 'ok' || Object.keys(response.value).length !== 1 || !Object.hasOwn(response.value, 'attestation')) return null
  const raw = response.value.attestation
  if (!raw || typeof raw !== 'object' || Array.isArray(raw) || Object.keys(raw).length !== attestationFields.length ||
      attestationFields.some(key => !Object.hasOwn(raw, key))) return null
  const fields = raw as Record<string, unknown>
  if (fields.kind !== kind || fields.challenge !== challenge || fields.localSpaceKey !== expected.localSpaceKey ||
      fields.hubKey !== expected.hubKey || fields.hubGeneration !== expected.hubGeneration || fields.credentialDigest !== '' ||
      !unb64url(fields.signature, 64)) return null
  if (kind === 'channel' ? fields.spaceId !== '' : typeof fields.spaceId !== 'string' ||
      !fields.spaceId.startsWith('sp_') || !unb64url(fields.spaceId.slice(3), 16)) return null
  return fields
}

export async function bindComposioExecutionSpace({ api, channel, current, signer, context, hubGeneration, localSpaceId }: Run): Promise<boolean> {
  const live = () => current() && channel.isOpen
  try {
    if (!live() || b64url(signer.publicKey) !== context.pairedDeviceKey) return false
    const reply = await channel.call('composioExecutionChallenge', { localSpaceId }, 10_000, live, undefined, 'local')
    if (!live() || reply.kind !== 'ok') return false
    const parsed = parseChallenge(reply.value, context, hubGeneration, Date.now())
    if (!parsed) return false
    const { challenge, localSpaceKey, hubKey, deadline } = parsed
    const valid = () => live() && Date.now() < deadline
    const proof = Buffer.from(['mexerica-composio-execution-channel-device-v1', context.environment, context.ownerRef,
      hubKey, hubGeneration, challenge, localSpaceKey, deadline].join('\0'))
    if (!valid()) return false
    const signature = b64url(signer.sign(proof))
    if (!valid()) return false
    const response = await api.execute({ kind: 'composioExecutionAuthorization', ...parsed, signature })
    if (!valid()) return false
    const channelProof = attestation(response, parsed, 'channel', challenge)
    if (!channelProof) return false
    const request = await channel.call('composioExecutionAuthorize', { attestation: channelProof }, 10_000, valid, undefined, 'local')
    if (!valid() || request.kind !== 'ok' || !request.value || typeof request.value !== 'object' ||
        Array.isArray(request.value) || Object.keys(request.value).length !== 2) return false
    const body = request.value as Record<string, unknown>
    if (body.localSpaceKey !== localSpaceKey || typeof body.hubProof !== 'string') return false
    const hubProof = body.hubProof
    const spaceProof = parseComposioSpaceProof(hubProof, Date.now())
    if (!spaceProof || spaceProof.deadline > deadline) return false
    const requestLive = () => valid() && Date.now() < spaceProof.deadline
    if (!requestLive()) return false
    const deviceSignature = b64url(signer.sign(Buffer.from(
      ['mexerica-composio-execution-device-v1', context.environment, hubProof].join('\0'))))
    if (!requestLive()) return false
    const space = await api.execute({ kind: 'composioExecutionSpace', localSpaceKey, hubProof,
      deadline: spaceProof.deadline, signature: deviceSignature })
    if (!requestLive()) return false
    const spaceAttestation = attestation(space, parsed, 'space', spaceProof.requestId)
    if (!spaceAttestation) return false
    const ack = await channel.call('composioExecutionBindSpace', { attestation: spaceAttestation }, 10_000, requestLive, undefined, 'local')
    return current() && Date.now() < spaceProof.deadline && ack.kind === 'ok' && !!ack.value && typeof ack.value === 'object' &&
      !Array.isArray(ack.value) && Object.keys(ack.value).length === 0
  } catch { return false }
}
