import assert from 'node:assert/strict'
import { randomBytes } from 'node:crypto'
import test from 'node:test'
import type { RelayLinkOptions } from '../main/fork-cloud/relay-socket.ts'
import * as wire from '../main/fork-cloud/crypto.ts'
import { fixture } from './test-support/fork-cloud-ceremony.ts'
import { loadMainModule } from './test-support/main-module.ts'

for (const outcome of ['success', 'wrongOwner', 'lostReply', 'wrongDeployment', 'superseded'] as const) {
  test(`pareamento oficial A2: ${outcome}`, async () => {
    const x = await fixture()
    const binding = { deviceId: 'dev_fixture', deviceKey: wire.b64url(x.signer.publicKey) }
    const account = { sessionEpoch: 1, on() {}, off() {}, verifiedDeviceBinding: () => binding }
    const requests: string[] = []
    let started = 0, stopped = 0, current = true
    const { bindOfficialPairing } = loadMainModule<typeof import('../main/fork-cloud/fork-official-pairing.ts')>('fork-cloud/fork-official-pairing', {
      '../../shared/fork-features': { officialDesktop: true },
      './account-api': { AccountApi: x.api }, './crypto': wire, './device-keys': { deviceSigner: async () => x.signer },
      './pins': x.pins, './relay-socket': { RelayLink: class {
        readonly options: RelayLinkOptions
        constructor(options: RelayLinkOptions) { this.options = options }
        start() {
          started++
          assert.deepEqual(this.options.hostSignPub, x.host)
          assert.deepEqual(this.options.signer.publicKey, x.signer.publicKey)
          assert.equal(this.options.cloudURL, x.principal.deployment.origin)
          const channel = {
            isOpen: true,
            call: async (method: string) => {
              requests.push(method)
              assert.equal((await x.pins.readPin(x.principal, x.cid))?.grantId, 'grt_fixture')
              if (outcome === 'superseded') current = false
              return { kind: 'ok', value: { hostId: 'fixture-hub' } }
            },
            callWithPossession: async (hostId: string, method: string, body: unknown, _timeout: number, live: () => boolean) => {
              assert.equal(hostId, 'fixture-hub')
              assert.deepEqual(JSON.parse(JSON.stringify(body)), { hostId, sessionToken: 'fixture-not-a-token', grantId: 'grt_fixture' })
              assert.equal(live(), true)
              requests.push(method)
              if (outcome === 'lostReply') return { kind: 'unknown', reason: 'timeout' }
              return { kind: 'ok', value: { hostId, workspaceEpoch: 0, role: 'owner', expiresAt: Date.now() + 10_000, userId: outcome === 'wrongOwner' ? 'other-fixture' : x.principal.seal.userId } }
            },
          }
          this.options.onChannel?.(channel as never)
        }
        stop() { stopped++ }
      } },
    }, { setTimeout, clearTimeout })
    const handles = new Map<string, (...args: any[]) => any>()
    const ipcMain = { handle: (name: string, cb: (...args: any[]) => any) => handles.set(name, cb) }
    const { registerForkCloudService } = loadMainModule<typeof import('../main/fork-cloud/service.ts')>('fork-cloud/service', {
      './personal-runtime': {}, 'node:crypto': { randomBytes }, electron: { app: { once() {} }, ipcMain },
      './principal': { capturePrincipal: () => x.principal }, './account-api': { AccountApi: x.api }, './crypto': wire,
      './device-keys': { deviceSigner: async () => x.signer }, './enroll': x.mod, './connection': {}, './pins': x.pins,
    }, { Buffer, Object, URL, process })
    const frame = { url: 'file:///fixture/index.html?window=chat' }
    const sender = { mainFrame: frame, isDestroyed: () => false, send() {}, on() {} }
    const service = registerForkCloudService(account as never, {} as never, {} as never,
      () => [{ isDestroyed: () => false, webContents: sender }] as never, [frame.url], undefined, bindOfficialPairing)
    try {
      assert.deepEqual([...handles.keys()], ['forkCloud:invoke'])
      const handle = handles.get('forkCloud:invoke')!
      const event = { sender, senderFrame: frame }
      const invoke = (intent: unknown) => handle(event, intent)
      assert.equal((await handle({ sender, senderFrame: { ...frame } }, { kind: 'discover' })).registration, 'unavailable')
      assert.equal((await invoke({ kind: 'state' })).state.kind, 'needsLink')
      assert.equal(x.apiCalls('health'), 0)
      assert.equal((await invoke({ kind: 'connect', computerId: x.cid })).state.kind, 'notSent')
      assert.equal((await invoke({ kind: 'startLocal', profileId: 'fixture', claim: false })).state.kind, 'notSent')
      assert.equal((await invoke({ kind: 'discover' })).state.kind, 'needsLink')
      const initial = (await invoke({ kind: 'startRemote', computerId: x.cid })).state
      const waiting = (await invoke({ kind: 'check', attemptId: initial.attemptId })).state
      assert.equal(waiting.kind, 'waitingOwnerApproval')
      assert.equal(started, 0)
      x.approve()
      if (outcome === 'wrongDeployment') x.replyOnce('health', async () => ({ kind: 'unavailable' }))
      const confirmed = await service.invoke({ kind: 'confirm', attemptId: waiting.attemptId, code: waiting.code }, () => current)
      assert.equal(confirmed.state.kind, outcome === 'success' ? 'linked' : 'unknown')
      assert.equal((await x.pins.readPin(x.principal, x.cid))?.source, 'A2')
      await invoke({ kind: 'state' })
      await invoke({ kind: 'startRemote', computerId: x.cid })
      assert.equal(x.apiCalls('requestAccess'), 1)
      assert.equal(x.apiCalls('revealAccess'), 1)
      assert.equal(x.decisions(), 0)
      assert.equal(started, outcome === 'wrongDeployment' ? 0 : 1)
      assert.equal(stopped, started)
      assert.deepEqual(requests, outcome === 'wrongDeployment' ? [] : outcome === 'superseded' ? ['composioEnrollmentIdentity'] : ['composioEnrollmentIdentity', 'sessionAuthenticate'])
    } finally { service.dispose(); await x.clear() }
  })
}
