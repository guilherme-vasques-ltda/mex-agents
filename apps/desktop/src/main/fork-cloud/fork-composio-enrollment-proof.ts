import { createHash } from 'node:crypto'
import { b64url, unb64url, verifyEd25519 } from './crypto.ts'

const label = /^[A-Za-z0-9_-]{1,128}$/
const id = (value: unknown): value is string => typeof value === 'string' && label.test(value)
const positive = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value > 0
function canonical(value: unknown, length: number): value is string {
  if (typeof value !== 'string' || value.length !== Math.ceil(length * 4 / 3)) return false
  const raw = unb64url(value, length)
  return !!raw && b64url(raw) === value
}
const transcript = (domain: string, fields: readonly (string | number)[]) => Buffer.from([domain, ...fields].join('\0'))

function exact(value: unknown, keys: readonly string[]): Record<string, unknown> | null {
  if (!value || typeof value !== 'object' || Array.isArray(value) || Object.keys(value).length !== keys.length ||
      keys.some(key => !Object.hasOwn(value, key))) return null
  return value as Record<string, unknown>
}

function signed(key: string, signature: unknown, domain: string, fields: readonly (string | number)[]): boolean {
  return canonical(signature, 64) && verifyEd25519(unb64url(key, 32)!, unb64url(signature, 64)!, transcript(domain, fields))
}

export type EnrollmentInstallation = Readonly<{
  adminRoot: string
  workerRoot: string
  environment: string
  deploymentId: string
  manifestHash: string
  owner: string
  computerId: string
  grantId: string
  hostTransportKey: string
  pairedDeviceKey: string
  deviceKey: string
}>

const contexts = new WeakSet<object>()
const deviceMessages = new WeakMap<object, Buffer>()

export function enrollmentDeviceTranscript(challenge: NonNullable<ReturnType<typeof verifyEnrollmentChallenge>>): Buffer | undefined {
  const message = deviceMessages.get(challenge)
  return message && Buffer.from(message)
}

export function verifyEnrollmentContext(value: unknown, installed: EnrollmentInstallation, now: number) {
  const context = exact(value, ['deploymentId', 'manifestHash', 'computerId', 'grantId', 'hostTransportKey', 'hubKey', 'workerRoot',
    'contextSignature', 'pairingRecord'])
  if (!context || !positive(now) || !canonical(installed.adminRoot, 32) ||
      !(['deploymentId', 'manifestHash', 'computerId', 'grantId', 'hostTransportKey', 'workerRoot'] as const)
        .every(key => context[key] === installed[key])) return null
  const record = exact(context.pairingRecord, ['environment', 'ownerRef', 'pairedDeviceKey', 'deviceKey', 'ownerDigest',
    'anchorGeneration', 'pairingGeneration', 'expiresAt', 'signature'])
  if (!record) return null
  const { environment, ownerRef, pairedDeviceKey, deviceKey, ownerDigest, anchorGeneration, pairingGeneration, expiresAt } = record
  const { hubKey, workerRoot, hostTransportKey } = context
  const ownerHash = createHash('sha256').update('mexerica-composio-owner-v2\0').update(installed.owner).digest('base64url')
  if (!id(environment) || environment !== installed.environment || !id(ownerRef) ||
      !canonical(pairedDeviceKey, 32) || pairedDeviceKey !== installed.pairedDeviceKey ||
      !canonical(deviceKey, 32) || deviceKey !== installed.deviceKey || ownerHash !== ownerDigest ||
      !canonical(workerRoot, 32) || !canonical(hubKey, 32) || !canonical(hostTransportKey, 32) ||
      new Set([hubKey, workerRoot, hostTransportKey, installed.adminRoot, pairedDeviceKey, deviceKey]).size !== 6 ||
      !positive(anchorGeneration) || !positive(pairingGeneration) || !positive(expiresAt) || expiresAt <= now) return null
  const fields = [environment, ownerRef, pairedDeviceKey, deviceKey, ownerHash, anchorGeneration, pairingGeneration, expiresAt] as const
  const contextFields = [installed.deploymentId, installed.manifestHash, installed.computerId, installed.grantId, hostTransportKey,
    hubKey, workerRoot, ...fields] as const
  if (!signed(installed.adminRoot, record.signature, 'mexerica-composio-pairing-record-v2', fields) ||
      !signed(installed.adminRoot, context.contextSignature, 'mexerica-composio-context-v1', contextFields)) return null
  const verified = Object.freeze({ environment, ownerRef, hubKey, workerRoot, pairedDeviceKey, deviceKey, ownerDigest: ownerHash,
    anchorGeneration, pairingGeneration, expiresAt, signature: record.signature })
  contexts.add(verified)
  return verified
}

export function verifyEnrollmentChallenge(value: unknown, context: NonNullable<ReturnType<typeof verifyEnrollmentContext>>, now: number) {
  const envelope = exact(value, ['challenge', 'workerSignature', 'pairingRecord'])
  const challenge = exact(envelope?.challenge, ['environment', 'ownerRef', 'hubKey', 'deviceKey', 'anchorGeneration', 'pairingGeneration',
    'operation', 'revokedGeneration', 'nonce', 'issuedAt', 'expiresAt'])
  const record = exact(envelope?.pairingRecord, ['environment', 'ownerRef', 'pairedDeviceKey', 'deviceKey', 'ownerDigest',
    'anchorGeneration', 'pairingGeneration', 'expiresAt', 'signature'])
  if (!contexts.has(context) || !envelope || !challenge || !record || !positive(now) ||
      Object.keys(record).some(key => record[key] !== context[key as keyof typeof context]) ||
      !(['environment', 'ownerRef', 'hubKey', 'deviceKey', 'anchorGeneration', 'pairingGeneration'] as const)
        .every(key => challenge[key] === context[key])) return null
  const { operation, revokedGeneration, nonce, issuedAt, expiresAt } = challenge
  const revoked = operation === 'create' && (revokedGeneration === 0 || revokedGeneration === null) ? 0
    : operation === 'replace' && positive(revokedGeneration) ? revokedGeneration : null
  if ((operation !== 'create' && operation !== 'replace') || revoked === null || !canonical(nonce, 32) ||
      !positive(issuedAt) || !positive(expiresAt) || issuedAt > now || expiresAt <= now ||
      expiresAt > context.expiresAt || expiresAt - issuedAt > 120_000) return null
  const fields = [context.environment, context.ownerRef, context.hubKey, context.deviceKey, context.anchorGeneration,
    context.pairingGeneration, operation, revoked, nonce, issuedAt, expiresAt] as const
  if (!signed(context.workerRoot, envelope.workerSignature, 'mexerica-composio-enroll-worker-v2', fields)) return null
  const verified = Object.freeze({ operation, nonce, expiresAt, revokedGeneration: revoked, deviceKey: context.deviceKey,
    verifyHub: (signature: unknown) => signed(context.hubKey, signature, 'mexerica-composio-enroll-hub-v2', fields) })
  deviceMessages.set(verified, transcript('mexerica-composio-enroll-device-v2', fields))
  return verified
}
