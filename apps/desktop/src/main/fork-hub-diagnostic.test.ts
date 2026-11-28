import assert from 'node:assert/strict'
import { chmodSync, linkSync, lstatSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { readHubDiagnostic, recordHubDiagnostic, type HubDiagnostic } from './fork-hub-diagnostic.ts'

test('o registro privado guarda só o último código conhecido', { skip: !process.getuid }, (t) => {
  const dir = mkdtempSync(join(realpathSync(tmpdir()), 'diagnostico-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  assert.equal(readHubDiagnostic(dir), null)
  recordHubDiagnostic(dir, 'starting')
  recordHubDiagnostic(dir, 'service_exists')
  recordHubDiagnostic(dir, 'conteudo arbitrario' as HubDiagnostic)
  const path = join(dir, 'hub-diagnostic', 'host.log')
  assert.equal(lstatSync(join(dir, 'hub-diagnostic')).mode & 0o777, 0o700)
  assert.equal(lstatSync(path).mode & 0o777, 0o600)
  assert.equal(readFileSync(path, 'utf8'), 'service_exists\n')
  assert.equal(readHubDiagnostic(dir), 'service_exists')
  writeFileSync(path, 'conteudo arbitrario\n')
  assert.equal(readHubDiagnostic(dir), null)
})

test('o registro não lê nem altera arquivo por link ou com acesso a terceiros', { skip: !process.getuid }, (t) => {
  const dir = mkdtempSync(join(realpathSync(tmpdir()), 'diagnostico-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  recordHubDiagnostic(dir, 'running')
  const path = join(dir, 'hub-diagnostic', 'host.log')
  chmodSync(path, 0o644)
  recordHubDiagnostic(dir, 'start_failed')
  assert.equal(readHubDiagnostic(dir), null)
  assert.equal(readFileSync(path, 'utf8'), 'running\n')
  rmSync(path)
  const other = join(dir, 'other.log')
  writeFileSync(other, 'exited\n', { mode: 0o600 })
  for (const createLink of [symlinkSync, linkSync]) {
    createLink(other, path)
    assert.equal(readHubDiagnostic(dir), null)
    recordHubDiagnostic(dir, 'start_failed')
    assert.equal(readFileSync(other, 'utf8'), 'exited\n')
    rmSync(path)
  }
})
