import type { AccountApi } from './account-api.ts'
import type { openEnrollmentSession } from './fork-composio-enrollment-channel.ts'
import { confirmEnrollment, type EnrollmentConfirmation } from './fork-composio-enrollment-confirmation.ts'
import { enrollmentContextCommitment, type enrollmentJournal } from './fork-composio-enrollment-journal.ts'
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
  journal: ReturnType<typeof enrollmentJournal>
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
  const { api, installed, current, journal, now = Date.now } = run
  const safe = async () => current() && await run.recheckKey() === installed.deviceKey && current()
  const read = async () => {
    const result = await api.execute({ kind: 'composioEnrollmentContext' })
    if (result.kind !== 'ok' || !current()) return null
    const context = verifyEnrollmentContext(result.value.context, installed, now())
    const state = stateOf(result.value.state)
    if (!context || !state) return null
    const commitment = enrollmentContextCommitment([installed.adminRoot, installed.deploymentId, installed.manifestHash,
      installed.computerId, installed.grantId, installed.hostTransportKey, context.environment, context.ownerRef, context.ownerDigest,
      context.workerRoot, context.pairedDeviceKey, context.deviceKey, context.hubKey, context.anchorGeneration, context.pairingGeneration])
    return { context, state, commitment }
  }
  const recover = async (observed: Awaited<ReturnType<typeof read>>, pending: NonNullable<Awaited<ReturnType<typeof journal.read>>>): Promise<Outcome> => {
    if (!observed || observed.state.kind !== 'active' || observed.state.hubKey !== observed.context.hubKey ||
        observed.state.hubGeneration !== pending.generation || observed.commitment !== pending.context || !await safe()) return { kind: 'unknown' }
    await journal.resolve()
    return current() ? { kind: 'active', hubGeneration: pending.generation } : { kind: 'unknown' }
  }
  let uncertain = true
  try {
    const pending = await journal.read()
    uncertain = pending !== null
    if (pending && action === 'confirm') return { kind: 'unknown' }
    if (!await safe() || (await api.execute({ kind: 'health' })).kind !== 'ok' || !current()) return { kind: uncertain ? 'unknown' : 'refused' }
    const prior = await read()
    if (pending) return await recover(prior, pending)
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
    const marker = { context: prior.commitment, generation }
    let recorded = false
    const result = await run.withChannel(JSON.stringify(envelope.value), session => confirmEnrollment(
      session, context, run.confirmNative, async challenge => {
        uncertain = true
        await journal.begin(marker)
        recorded = true
        if (!session.authorized() || !await safe()) throw new Error('enrollment_session_changed')
        return run.sign(challenge)
      }, now, proof.nonce))
    if (result?.kind === 'cancelled') return { kind: 'cancelled' }
    if (result?.kind === 'confirmed' && await safe()) {
      await api.execute({ kind: 'composioEnrollmentConfirm', nonce: result.nonce, deviceSignature: result.deviceSignature,
        hubSignature: result.hubSignature })
    }
    if (!recorded) return { kind: uncertain && await journal.read() ? 'unknown' : 'refused' }
    return await safe() ? await recover(await read(), marker) : { kind: 'unknown' }
  } catch {
    return { kind: uncertain ? 'unknown' : 'refused' }
  }
}
