import type { AccountApi } from './account-api.ts'
import type { enrollmentJournal } from './fork-composio-enrollment-journal.ts'

export async function recoverRetiredEnrollment(api: Pick<AccountApi, 'execute'>, journal: ReturnType<typeof enrollmentJournal>,
  current: () => boolean): Promise<'refused' | 'unknown' | 'retired'> {
  try {
    const pending = await journal.read()
    if (!pending) return 'refused'
    if (!current() || (await api.execute({ kind: 'health' })).kind !== 'ok' || !current()) return 'unknown'
    const proof = await api.execute({ kind: 'composioEnrollmentRecovery', ...pending })
    if (proof.kind !== 'ok' || !current() || Object.keys(proof.value).length !== 3 ||
        proof.value.kind !== 'retired' || proof.value.context !== pending.context || proof.value.generation !== pending.generation) return 'unknown'
    const unchanged = await journal.read()
    if (!current() || unchanged?.context !== pending.context || unchanged.generation !== pending.generation) return 'unknown'
    try { await journal.resolve() }
    catch { if (await journal.read() !== null) return 'unknown' }
    return 'retired'
  } catch {
    return 'unknown'
  }
}
