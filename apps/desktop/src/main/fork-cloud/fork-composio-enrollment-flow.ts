import type { AccountApi } from './account-api.ts'
import type { openEnrollmentSession } from './fork-composio-enrollment-channel.ts'
import { confirmEnrollment, type EnrollmentConfirmation } from './fork-composio-enrollment-confirmation.ts'
import { verifyEnrollmentChallenge, verifyEnrollmentContext, type EnrollmentInstallation } from './fork-composio-enrollment-proof.ts'

type Session = NonNullable<Awaited<ReturnType<typeof openEnrollmentSession>>>
type Proof = NonNullable<ReturnType<typeof verifyEnrollmentChallenge>>
type Api = Pick<AccountApi, 'execute'>
type State = { kind: 'unregistered' } | { kind: 'active' | 'revoked'; hubKey: string; hubGeneration: number }
type Outcome = { kind: 'refused' | 'cancelled' | 'unknown' | 'unregistered' | 'revoked' } |
  { kind: 'active'; hubGeneration: number }
type Run = {
  api: Api
  installed: EnrollmentInstallation
  current: () => boolean
  recheckKey: () => Promise<string>
  confirmNative: (operation: Proof['operation'], hubKey: string) => Promise<boolean>
  sign: (challenge: Proof) => Promise<string>
  withChannel: (envelope: string, action: (session: Session) => Promise<EnrollmentConfirmation>) => Promise<EnrollmentConfirmation | null>
  now?: () => number
}

function stateOf(value: unknown): State | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null
  const row = value as Record<string, unknown>
  if (row.kind === 'unregistered' && Object.keys(row).length === 1) return { kind: 'unregistered' }
  if ((row.kind === 'active' || row.kind === 'revoked') && Object.keys(row).length === 3 &&
      typeof row.hubKey === 'string' && /^[A-Za-z0-9_-]{43}$/.test(row.hubKey) &&
      typeof row.hubGeneration === 'number' && Number.isSafeInteger(row.hubGeneration) && row.hubGeneration > 0)
    return { kind: row.kind, hubKey: row.hubKey, hubGeneration: row.hubGeneration }
  return null
}

export async function enrollManagedHub(run: Run, action: 'status' | 'confirm'): Promise<Outcome> {
  const { api, installed, current, now = Date.now } = run
  const safe = async () => current() && await run.recheckKey() === installed.deviceKey && current()
  const read = async () => {
    const result = await api.execute({ kind: 'composioEnrollmentContext' })
    if (result.kind !== 'ok' || !current()) return null
    const context = verifyEnrollmentContext(result.value.context, installed, now())
    const state = stateOf(result.value.state)
    return context && state ? { context, state } : null
  }
  let attempted = false
  try {
    if (!await safe() || (await api.execute({ kind: 'health' })).kind !== 'ok' || !current()) return { kind: 'refused' }
    const prior = await read()
    if (!prior) return { kind: 'refused' }
    const { context, state } = prior
    if (state.kind === 'active') return state.hubKey === context.hubKey && await safe()
      ? { kind: 'active', hubGeneration: state.hubGeneration } : { kind: 'refused' }
    if (action === 'status') return { kind: state.kind }
    const operation = state.kind === 'revoked' ? 'replace' : 'create'
    const revokedGeneration = state.kind === 'revoked' ? state.hubGeneration : 0
    if (state.kind === 'revoked' && state.hubKey === context.hubKey) return { kind: 'refused' }
    if (!await safe()) return { kind: 'refused' }
    const envelope = await api.execute({ kind: 'composioEnrollmentChallenge', operation, hubKey: context.hubKey })
    if (envelope.kind !== 'ok' || !current()) return { kind: 'refused' }
    const proof = verifyEnrollmentChallenge(envelope.value, context, now())
    const generation = revokedGeneration + 1
    if (!proof || proof.operation !== operation || proof.revokedGeneration !== revokedGeneration ||
        !Number.isSafeInteger(generation) || !await safe()) return { kind: 'refused' }
    const result = await run.withChannel(JSON.stringify(envelope.value), session => confirmEnrollment({
      ...session,
      confirm: (nonce, signature) => {
        attempted = true
        return session.confirm(nonce, signature)
      },
    }, context, run.confirmNative, run.sign, now, proof.nonce))
    if (result?.kind === 'cancelled') return { kind: 'cancelled' }
    if (result?.kind === 'confirmed' && await safe()) {
      const reply = await api.execute({ kind: 'composioEnrollmentConfirm', nonce: result.nonce, deviceSignature: result.deviceSignature,
        hubSignature: result.hubSignature })
      if (reply.kind === 'ok' && Object.keys(reply.value).length === 1 && reply.value.hubGeneration === generation && await safe())
        return { kind: 'active', hubGeneration: generation }
    }
    if (!attempted && result?.kind !== 'unknown') return { kind: 'refused' }
    if (await safe()) {
      const observed = await read()
      if (observed?.state.kind === 'active' && observed.state.hubKey === context.hubKey && observed.state.hubGeneration === generation &&
          observed.context.signature === context.signature && await safe()) return { kind: 'active', hubGeneration: generation }
    }
    return { kind: 'unknown' }
  } catch {
    return { kind: attempted ? 'unknown' : 'refused' }
  }
}
