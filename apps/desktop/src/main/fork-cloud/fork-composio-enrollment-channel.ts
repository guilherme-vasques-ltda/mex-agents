import type { Channel } from './channel.ts'

type EnrollmentChannel = Pick<Channel, 'call' | 'callWithPossession' | 'isOpen'>
const timeout = 10_000

function object(value: unknown): Record<string, unknown> | null {
  return value && typeof value === 'object' && !Array.isArray(value) ? value as Record<string, unknown> : null
}

export async function authenticateEnrollmentChannel(channel: EnrollmentChannel, owner: string, tokenForHub: () => Promise<string>, current: () => boolean, grantId?: string) {
  const live = () => channel.isOpen && current()
  if (!live()) return null
  const identity = await channel.call('composioEnrollmentIdentity', {}, timeout, live)
  const value = identity.kind === 'ok' ? object(identity.value) : null
  const hostId = value?.hostId
  if (!live() || !value || Object.keys(value).length !== 1 || typeof hostId !== 'string' ||
      hostId.length > 256 || !hostId.trim() || /[\x00-\x1f\x7f]/.test(hostId)) return null
  const sessionToken = await tokenForHub()
  if (!live() || !sessionToken) return null
  const authenticated = await channel.callWithPossession(hostId, 'sessionAuthenticate',
    grantId === undefined ? { hostId, sessionToken } : { hostId, sessionToken, grantId }, timeout, live)
  const session = authenticated.kind === 'ok' ? object(authenticated.value) : null
  const epoch = session?.workspaceEpoch
  const expiresAt = session?.expiresAt
  if (!live() || !session || Object.keys(session).length !== 5 || session.hostId !== hostId || session.userId !== owner ||
      session.role !== 'owner' || typeof epoch !== 'number' || !Number.isSafeInteger(epoch) || epoch < 0 ||
      typeof expiresAt !== 'number' || !Number.isSafeInteger(expiresAt) || expiresAt <= Date.now()) return null
  const authorized = () => live() && Date.now() < expiresAt
  return { hostId, epoch, authorized }
}

export async function openEnrollmentSession(channel: EnrollmentChannel, owner: string, tokenForHub: () => Promise<string>, current: () => boolean, a2?: { grantId: string; envelope: string }) {
  const payload = a2 ? { envelope: a2.envelope } : {}
  const grantId = a2?.grantId
  if (a2 && (!a2.envelope || Buffer.byteLength(a2.envelope) > 4096)) return null
  const session = await authenticateEnrollmentChannel(channel, owner, tokenForHub, current, grantId)
  if (!session?.authorized()) return null
  const { hostId, epoch, authorized } = session
  return {
    authorized,
    challenge: () => channel.callWithPossession(hostId, 'composioEnrollmentChallenge', { workspaceEpoch: epoch, ...payload }, timeout, authorized),
    confirm: (nonce: string, deviceSignature: string) => channel.callWithPossession(hostId, 'composioEnrollmentConfirm',
      { workspaceEpoch: epoch, nonce, deviceSignature, ...payload }, timeout, authorized),
  }
}
