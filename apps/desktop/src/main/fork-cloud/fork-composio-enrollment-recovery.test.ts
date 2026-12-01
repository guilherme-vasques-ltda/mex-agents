import assert from 'node:assert/strict'
import { promises as fs } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { loadMainModule } from '../../shared/test-support/main-module.ts'
import type { AccountIntent, AccountResult } from './account-api.ts'
import { enrollmentJournal } from './fork-composio-enrollment-journal.ts'
import { recoverRetiredEnrollment } from './fork-composio-enrollment-recovery.ts'

const pending = { context: 'b'.repeat(64), generation: 3 }
const receipt = { kind: 'retired', ...pending }
const ok = (value: Record<string, unknown>): AccountResult => ({ kind: 'ok', value })

test('a retirada exige a pendência real da mesma conta, sem consultar o Hub ou assinar', async t => {
  const root = await fs.mkdtemp(join(tmpdir(), 'enrollment-recovery-'))
  t.after(() => fs.rm(root, { recursive: true, force: true }))
  const original = enrollmentJournal(root, 'a'.repeat(64))
  const sameAccountAfterRestart = enrollmentJournal(root, 'a'.repeat(64))
  const otherAccount = enrollmentJournal(root, 'c'.repeat(64))
  const calls: AccountIntent[] = []
  const api = { async execute(intent: AccountIntent) {
    calls.push(intent)
    return intent.kind === 'health' ? ok({}) : ok(receipt)
  } }
  await original.begin(pending)
  assert.equal(await recoverRetiredEnrollment(api, otherAccount, () => true), 'refused')
  assert.deepEqual(calls, [])
  assert.deepEqual(await original.read(), pending)
  assert.equal(await recoverRetiredEnrollment(api, sameAccountAfterRestart, () => true), 'retired')
  assert.deepEqual(calls, [{ kind: 'health' }, { kind: 'composioEnrollmentRecovery', ...pending }])
  assert.equal(await original.read(), null)
  assert.equal(await recoverRetiredEnrollment(api, sameAccountAfterRestart, () => true), 'refused')
  assert.equal(calls.length, 2)
})

test('nega falhas, respostas inexatas e troca de sessão durante a consulta', async t => {
  const root = await fs.mkdtemp(join(tmpdir(), 'enrollment-recovery-'))
  t.after(() => fs.rm(root, { recursive: true, force: true }))
  const journal = enrollmentJournal(root, 'a'.repeat(64))
  await journal.begin(pending)
  const refused: AccountResult = { kind: 'refused', status: 404, code: 'not_found' }
  for (const reply of [refused, { kind: 'unknown' } as const, ok({}), ok({ ...receipt, kind: 'active' }),
    ok({ ...receipt, context: 'c'.repeat(64) }), ok({ ...receipt, generation: 4 }),
    ok({ ...receipt, generation: '3' }), ok({ ...receipt, extra: true })]) {
    const api = { execute: async (intent: AccountIntent) => intent.kind === 'health' ? ok({}) : reply }
    assert.equal(await recoverRetiredEnrollment(api, journal, () => true), 'unknown')
    assert.deepEqual(await journal.read(), pending)
  }

  for (const stop of ['health', 'composioEnrollmentRecovery', 'deployment']) {
    let current = true
    const calls: string[] = []
    const api = { async execute(intent: AccountIntent) {
      calls.push(intent.kind)
      if (stop === 'deployment') return { kind: 'unavailable' } as const
      if (intent.kind === stop) current = false
      return ok(receipt)
    } }
    assert.equal(await recoverRetiredEnrollment(api, journal, () => current), 'unknown')
    assert.deepEqual(calls, stop === 'composioEnrollmentRecovery' ? ['health', stop] : ['health'])
    assert.deepEqual(await journal.read(), pending)
  }

  const api = { execute: async () => ok(receipt) }
  const broken = { ...journal, async resolve() { throw new Error('fixture: fsync') } }
  assert.equal(await recoverRetiredEnrollment(api, broken, () => true), 'unknown')
  assert.deepEqual(await journal.read(), pending)
})

test('uma marca substituída durante a consulta não é apagada pelo comprovante da anterior', async t => {
  const root = await fs.mkdtemp(join(tmpdir(), 'enrollment-recovery-'))
  t.after(() => fs.rm(root, { recursive: true, force: true }))
  const journal = enrollmentJournal(root, 'a'.repeat(64))
  const replacement = { ...pending, generation: 4 }
  await journal.begin(pending)
  const api = { async execute(intent: AccountIntent) {
    if (intent.kind === 'composioEnrollmentRecovery') {
      await journal.resolve()
      await journal.begin(replacement)
    }
    return ok(receipt)
  } }
  assert.equal(await recoverRetiredEnrollment(api, journal, () => true), 'unknown')
  assert.deepEqual(await journal.read(), replacement)
})

test('a retirada já gravada permanece conclusiva se a janela ficar indisponível durante a remoção', async t => {
  const root = await fs.mkdtemp(join(tmpdir(), 'enrollment-recovery-'))
  t.after(() => fs.rm(root, { recursive: true, force: true }))
  const journal = enrollmentJournal(root, 'a'.repeat(64))
  await journal.begin(pending)
  let current = true
  const disk = { ...journal, async resolve() {
    current = false
    await journal.resolve()
  } }
  assert.equal(await recoverRetiredEnrollment({ execute: async () => ok(receipt) }, disk, () => current), 'retired')
  assert.equal(await journal.read(), null)
})

test('após falha de sincronização pós-unlink, só a ausência sincronizada encerra a retirada', async t => {
  const root = await fs.mkdtemp(join(tmpdir(), 'enrollment-recovery-'))
  t.after(() => fs.rm(root, { recursive: true, force: true }))
  const journal = enrollmentJournal(root, 'a'.repeat(64))
  const open = fs.open.bind(fs)
  for (const failures of [1, 2]) {
    await journal.begin(pending)
    let syncAttempts = 0
    const patch = t.mock.method(fs, 'open', async (...args: Parameters<typeof open>) => {
      const handle = await open(...args)
      if (args[0] === root) {
        const sync = handle.sync.bind(handle)
        handle.sync = async () => {
          if (++syncAttempts <= failures) throw new Error('fixture: fsync')
          await sync()
        }
      }
      return handle
    })
    try {
      assert.equal(await recoverRetiredEnrollment({ execute: async () => ok(receipt) }, journal, () => true),
        failures === 1 ? 'retired' : 'unknown')
      assert.equal(syncAttempts, 2)
    } finally { patch.mock.restore() }
    assert.equal(await journal.read(), null)
  }
})

test('o Main consulta sem custódia e não confunde recuperação com inscrição ativa', async t => {
  const root = await fs.mkdtemp(join(tmpdir(), 'enrollment-recovery-'))
  t.after(() => fs.rm(root, { recursive: true, force: true }))
  const namespace = 'a'.repeat(64)
  const journal = enrollmentJournal(root, namespace)
  const calls: string[] = []
  let custodyAvailable = false
  const { officialComposioEnrollment } = loadMainModule<typeof import('./fork-composio-enrollment-main.ts')>('fork-cloud/fork-composio-enrollment-main', {
    'node:crypto': {}, electron: { app: { getPath: () => root } },
    '../../shared/fork-features': { officialDesktop: true }, '../../shared/bidi': {}, '../../renderer/lib/fork-i18n': {},
    '../environment': { officialLoginConfig: { composioAdminRoot: 'admin-fixture', composioWorkerRoot: 'worker-fixture' } },
    '../fork-idioma': {}, './account-api': { AccountApi: class {
      async execute(intent: AccountIntent) { calls.push(intent.kind); return ok(receipt) }
    } },
    './fork-composio-enrollment-channel': {}, './fork-official-pairing': {},
    './fork-composio-enrollment-flow': { enrollManagedHub: async (_run: unknown, action: string) => {
      assert.equal(action, 'status')
      calls.push('active-status')
      return { kind: 'active', hubGeneration: pending.generation }
    } },
    './fork-composio-enrollment-journal': { enrollmentJournal },
    './fork-composio-enrollment-recovery': { recoverRetiredEnrollment },
    './fork-composio-enrollment-keys': { enrollmentCustody: async () => {
      calls.push('custody')
      return custodyAvailable ? { readPublic: async () => 'fixture' } : null
    } },
    './principal': { capturePrincipal: () => ({ namespace, current: () => true, deployment: {}, seal: {} }) },
  }, { process: { platform: 'darwin' } })
  const account = {} as never
  const window = { isDestroyed: () => false } as never
  const computerId = 'AAAAAAAAAAAAAAAAAAAAAA'
  await journal.begin(pending)
  assert.equal(await officialComposioEnrollment(account, window, { kind: 'composioConfirm', computerId }, () => true), 'unknown')
  assert.equal(await officialComposioEnrollment(account, window, { kind: 'composioPrepare', computerId }, () => true), 'unknown')
  assert.deepEqual(calls, ['custody'])
  assert.deepEqual(await journal.read(), pending)
  assert.equal(await officialComposioEnrollment(account, window, { kind: 'composioStatus' }, () => true), 'retired')
  assert.equal(await journal.read(), null)
  custodyAvailable = true
  assert.equal(await officialComposioEnrollment(account, window, { kind: 'composioStatus', computerId }, () => true), 'active')
  assert.deepEqual(calls, ['custody', 'health', 'composioEnrollmentRecovery', 'custody', 'active-status'])
})
