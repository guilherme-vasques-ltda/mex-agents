import assert from 'node:assert/strict'
import { chmod, mkdtemp, mkdir, rm, writeFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { officialAccount, officialAccountPlist, officialConfigHash } from './fork-official-account.ts'
import { officialRelayConfig } from '../main/fork-account/config.ts'

const fields = {
  clerkPublishableKey: `pk_live_${Buffer.from('clerk.example.invalid$').toString('base64')}`,
  clerkFrontendOrigin: 'https://clerk.example.invalid',
  clerkProxyOrigin: 'https://auth.example.invalid',
  clerkTokenOrigin: 'https://app.example.invalid',
}
const plist = (values: Record<string, string>) => `<plist version="1.0"><dict>${Object.entries(values).map(([key, value]) => `<key>${key}</key><string>${value}</string>`).join('')}</dict></plist>`
const relay = { cloudURL: 'https://relay.example.invalid', deploymentId: 'main-fixture', manifestHash: 'a'.repeat(64) }

test('raízes públicas da inscrição entram juntas no hash do build oficial', () => {
  const composioAdminRoot = Buffer.alloc(32, 1).toString('base64url')
  const composioWorkerRoot = Buffer.alloc(32, 2).toString('base64url')
  const config = officialAccountPlist(plist({ ...fields, ...relay, composioAdminRoot, composioWorkerRoot }))
  assert.ok(config)
  assert.equal(config.composioAdminRoot, composioAdminRoot)
  assert.equal(config.composioWorkerRoot, composioWorkerRoot)
  assert.notEqual(officialConfigHash(config), officialConfigHash(officialAccountPlist(plist({ ...fields, ...relay }))!))
  assert.equal(officialAccountPlist(plist({ ...fields, ...relay, composioAdminRoot })), null)
  assert.equal(officialAccountPlist(plist({ ...fields, ...relay, composioAdminRoot, composioWorkerRoot: composioAdminRoot })), null)
  assert.equal(officialAccountPlist(plist({ ...fields, composioAdminRoot, composioWorkerRoot })), null)
})

test('login oficial não habilita pareamento sem os três campos do relay no artefato', () => {
  const login = officialAccountPlist(plist(fields))!
  assert.equal(officialRelayConfig(login).kind, 'unavailable')
  for (const key of Object.keys(relay)) {
    const incomplete = { ...fields, ...Object.fromEntries(Object.entries(relay).filter(([field]) => field !== key)) }
    assert.equal(officialAccountPlist(plist(incomplete)), null)
  }
  assert.equal(officialAccountPlist(plist({ ...fields, ...relay, cloudURL: 'https://relay.example.invalid/path' })), null)
  assert.equal(officialAccountPlist(plist({ ...fields, ...relay, manifestHash: 'invalid' })), null)
  const config = officialAccountPlist(plist({ ...fields, ...relay }))!
  const qualified = officialRelayConfig(config)
  assert.equal(qualified.kind, 'configured')
  assert.equal(qualified.issuer, fields.clerkFrontendOrigin)
  assert.notEqual(officialConfigHash(config), officialConfigHash(login))
})

test('official configuration contains only public account inputs and produces a canonical pin', () => {
  const config = officialAccountPlist(plist(fields))
  assert.deepEqual(config, { environment: 'main', ...fields })
  assert.equal(officialConfigHash(config!), officialConfigHash(officialAccount({ ...fields, environment: 'main' })!))
  assert.notEqual(officialConfigHash(config!), officialConfigHash(officialAccountPlist(plist({ ...fields, clerkProxyOrigin: 'https://other.example.invalid' }))!))
})

test('official configuration rejects absent, extra, duplicate and invalid input', () => {
  assert.equal(officialAccount(null), null)
  for (const invalid of [
    plist({}), plist({ ...fields, deploymentId: 'unexpected' }),
    plist(fields).replace('</dict>', '<key>clerkTokenOrigin</key><string>https://app.example.invalid</string></dict>'),
    plist({ ...fields, clerkPublishableKey: fields.clerkPublishableKey.replace('pk_live_', 'pk_test_') }),
    plist({ ...fields, clerkFrontendOrigin: 'https://other.example.invalid' }),
    plist({ ...fields, clerkProxyOrigin: 'https://auth.example.invalid/path' }),
    plist({ ...fields, clerkTokenOrigin: 'https://user@auth.example.invalid' }),
  ]) assert.equal(officialAccountPlist(invalid), null)
})

test('official packaging rejects mismatched compilation and missing native staging', async t => {
  const dir = await mkdtemp(join(tmpdir(), 'desktop-official-'))
  t.after(() => rm(dir, { recursive: true, force: true }))
  const builder = createRequire(import.meta.url)('../../tools/fork-official-builder.cjs')
  const windows = process.platform === 'win32'
  const context = { packager: { projectDir: dir }, electronPlatformName: windows ? 'win32' : 'linux' }
  const config = officialAccountPlist(plist(fields))!
  const stage = join(dir, 'build/official')
  const hash = join(stage, 'out/main/official-config.sha256')
  await mkdir(join(stage, 'out/main'), { recursive: true })
  await assert.rejects(builder.beforePack(context), /configuration does not match/)
  await writeFile(join(stage, 'account-config.json'), JSON.stringify(config))
  await writeFile(hash, '0'.repeat(64))
  await assert.rejects(builder.beforePack(context), /configuration does not match/)
  await writeFile(hash, officialConfigHash(config))
  await writeFile(join(stage, 'account-config.json'), JSON.stringify({ ...config, ...relay }))
  await assert.rejects(builder.beforePack(context), /configuration does not match/)
  await writeFile(join(stage, 'account-config.json'), JSON.stringify(config))
  await writeFile(hash, officialConfigHash(config))
  await assert.rejects(builder.beforePack(context), /build\/native\/donnabot-host/)
  await mkdir(join(dir, 'build/native'))
  if (windows) {
    await writeFile(join(dir, 'build/native/donnabot-host.exe'), 'fixture')
    await assert.rejects(builder.beforePack(context), /donnabot-hostw\.exe/)
    await writeFile(join(dir, 'build/native/donnabot-hostw.exe'), 'fixture')
  } else {
    await writeFile(join(dir, 'build/native/donnabot-host'), 'fixture', { mode: 0o600 })
    await assert.rejects(builder.beforePack(context), /build\/native\/donnabot-host/)
    await chmod(join(dir, 'build/native/donnabot-host'), 0o700)
  }
  await builder.beforePack(context)
})
