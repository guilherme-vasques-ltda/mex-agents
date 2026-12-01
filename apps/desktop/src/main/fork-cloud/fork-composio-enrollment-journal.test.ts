import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { promises as fs } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { enrollmentJournal } from './fork-composio-enrollment-journal.ts'

const namespace = 'a'.repeat(64)
const pending = { context: 'b'.repeat(64), generation: 3 }

test('uma escrita vence e um processo novo lê a mesma confirmação pendente', async t => {
  const root = await fs.mkdtemp(join(tmpdir(), 'enrollment-journal-'))
  t.after(() => fs.rm(root, { recursive: true, force: true }))
  const journal = enrollmentJournal(root, namespace)
  const competing = { ...pending, generation: 4 }
  const outcomes = await Promise.allSettled([journal.begin(pending), journal.begin(competing)])
  const [winner] = outcomes.flatMap((outcome, index) => outcome.status === 'fulfilled' ? [index] : [])
  assert.equal(outcomes.filter(outcome => outcome.status === 'fulfilled').length, 1)
  const module = new URL('./fork-composio-enrollment-journal.ts', import.meta.url).href
  const read = `import { enrollmentJournal } from ${JSON.stringify(module)};
    process.stdout.write(JSON.stringify(await enrollmentJournal(process.argv[1], process.argv[2]).read()));`
  assert.deepEqual(JSON.parse(execFileSync(process.execPath, ['--disable-warning=MODULE_TYPELESS_PACKAGE_JSON',
    '--experimental-strip-types', '--input-type=module', '-e', read, root, namespace], { encoding: 'utf8' })), winner === 0 ? pending : competing)
  const [file] = await fs.readdir(root)
  assert.equal((await fs.stat(join(root, file))).mode & 0o777, 0o600)
  await journal.resolve()
  assert.equal(await journal.read(), null)
  await fs.symlink('absent', join(root, file))
  await assert.rejects(journal.read(), { code: 'ELOOP' })
  await fs.unlink(join(root, file))
  await fs.writeFile(join(root, file), '{}', { mode: 0o600 })
  await assert.rejects(journal.read(), /enrollment_pending_invalid/)
})

test('falhas antes de publicar e depois de publicar não atestam gravação durável', async t => {
  const root = await fs.mkdtemp(join(tmpdir(), 'enrollment-sync-'))
  t.after(() => fs.rm(root, { recursive: true, force: true }))
  const journal = enrollmentJournal(root, namespace)
  const open = fs.open.bind(fs)
  let fail: 'file' | 'directory' | null = 'file'
  const patch = t.mock.method(fs, 'open', async (...args: Parameters<typeof open>) => {
    const handle = await open(...args)
    if (fail === (args[0] === root ? 'directory' : 'file'))
      handle.sync = async () => { throw new Error('fixture: fsync') }
    return handle
  })

  await assert.rejects(journal.begin(pending), /fixture: fsync/)
  assert.deepEqual(await fs.readdir(root), [])
  fail = 'directory'
  await assert.rejects(journal.begin(pending), /fixture: fsync/)
  assert.deepEqual(await journal.read(), pending)
  await assert.rejects(journal.resolve(), /fixture: fsync/)
  await assert.rejects(journal.read(), /fixture: fsync/)
  patch.mock.restore()
  assert.equal(await journal.read(), null)
})
