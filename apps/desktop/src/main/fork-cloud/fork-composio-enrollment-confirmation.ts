import type { openEnrollmentSession } from './fork-composio-enrollment-channel.ts'
import { verifyEnrollmentChallenge, type verifyEnrollmentContext } from './fork-composio-enrollment-proof.ts'

type Context = NonNullable<ReturnType<typeof verifyEnrollmentContext>>
type Challenge = NonNullable<ReturnType<typeof verifyEnrollmentChallenge>>
type Session = NonNullable<Awaited<ReturnType<typeof openEnrollmentSession>>>

export type EnrollmentConfirmation =
  | { kind: 'refused' | 'cancelled' | 'unknown' }
  | { kind: 'confirmed'; nonce: string; deviceSignature: string; hubSignature: string }

export async function confirmEnrollment(
  session: Session,
  context: Context,
  confirmNative: (operation: Challenge['operation'], hubKey: string) => Promise<boolean>,
  sign: (challenge: Challenge) => Promise<string>,
  wallClock: () => number = Date.now,
  expectedNonce?: string,
): Promise<EnrollmentConfirmation> {
  const started = performance.now()
  const initial = wallClock()
  const now = () => Math.max(wallClock(), initial + Math.floor(performance.now() - started))
  let submitted = false
  try {
    if (!session.authorized()) return { kind: 'refused' }
    const reply = await session.challenge()
    const challenge = reply.kind === 'ok' ? verifyEnrollmentChallenge(reply.value, context, now()) : null
    if (!challenge || (expectedNonce !== undefined && challenge.nonce !== expectedNonce) || !session.authorized()) return { kind: 'refused' }
    if (!await confirmNative(challenge.operation, context.hubKey)) return { kind: 'cancelled' }
    const live = () => session.authorized() && now() < challenge.expiresAt
    if (!live()) return { kind: 'refused' }
    const deviceSignature = await sign(challenge)
    if (!live()) return { kind: 'refused' }
    submitted = true
    const result = await session.confirm(challenge.nonce, deviceSignature)
    const value = result.kind === 'ok' && result.value && typeof result.value === 'object' && !Array.isArray(result.value)
      ? result.value as Record<string, unknown> : null
    if (!live() || !value || Object.keys(value).length !== 1 || typeof value.hubSignature !== 'string' ||
        !challenge.verifyHub(value.hubSignature)) return { kind: 'unknown' }
    return { kind: 'confirmed', nonce: challenge.nonce, deviceSignature, hubSignature: value.hubSignature }
  } catch {
    return { kind: submitted ? 'unknown' : 'refused' }
  }
}
