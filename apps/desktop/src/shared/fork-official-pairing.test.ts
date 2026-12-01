import assert from 'node:assert/strict'
import { randomBytes } from 'node:crypto'
import { readFile, unlink, writeFile } from 'node:fs/promises'
import test from 'node:test'
import type { RelayLinkOptions } from '../main/fork-cloud/relay-socket.ts'
import * as wire from '../main/fork-cloud/crypto.ts'
import { fixture } from './test-support/fork-cloud-ceremony.ts'
import { loadMainModule } from './test-support/main-module.ts'

test('pareamento oficial A2 usa o compromisso de sessão que o Hub reconhece', () => {
  const device = new Uint8Array(32).fill(42)
  const nonce = new Uint8Array(32).fill(19)
  assert.equal(wire.b64url(wire.officialA2Commit(device, nonce)), 'AUvSHqxTtGb_0pApsG6E_za1UFjIHzNRCABe0G2yzWM')
  assert.notDeepEqual(wire.officialA2Commit(device, nonce), wire.sasCommit(device, nonce))
})

test('pareamento oficial A2 conserva o recibo anterior até comprovar a revogação', async () => {
  const x = await fixture()
  try {
    const signKey = wire.b64url(x.host)
    const attempt = new x.mod.Enrollment(x.principal, x.cid, signKey, undefined, true)
    await attempt.start()
    const waiting = await attempt.check()
    x.approve()
    assert.equal((await attempt.confirmCode(waiting.code!)).kind, 'linked')
    const path = x.pins.pinPath(x.principal, x.cid)
    const old = await readFile(path)
    x.replacePinSigner()
    await assert.rejects(x.pins.readPin(x.principal, x.cid), /Different device generation/)
    const prepare = () => x.pins.prepareOfficialPin(x.principal, x.cid, signKey, new x.api() as never)
    await writeFile(`${path}.pending`, old, { mode: 0o600 })
    await assert.rejects(prepare, { code: 'PIN_PUBLICATION_PENDING' })
    assert.equal(x.apiCalls('listGrants'), 0)
    await unlink(`${path}.pending`)
    for (const grants of [[{ grantId: 'grt_fixture' }], [{}]]) {
      x.replyOnce('listGrants', async () => ({ kind: 'ok', value: { grants } }))
      assert.equal(await prepare(), false)
      assert.deepEqual(await readFile(path), old)
    }
    x.replyOnce('listGrants', async () => ({ kind: 'ok', value: { grants: [] } }))
    assert.equal(await prepare(), true)
    assert.equal(await x.pins.readPin(x.principal, x.cid), null)
    assert.deepEqual(await readFile(`${path}.revoked-grt_fixture`), old)
    assert.equal(x.apiCalls('requestAccess'), 1)
  } finally { await x.clear() }
})

for (const outcome of ['success', 'wrongOwner', 'lostReply', 'wrongDeployment', 'superseded', 'interruptedPublication'] as const) {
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
    let accountSessionCurrent = true
    const { registerForkCloudService } = loadMainModule<typeof import('../main/fork-cloud/service.ts')>('fork-cloud/service', {
      './personal-runtime': {}, 'node:crypto': { randomBytes }, electron: { app: { once() {} }, ipcMain },
      './principal': { capturePrincipal: () => accountSessionCurrent ? x.principal : null }, './account-api': { AccountApi: x.api }, './crypto': wire,
      './device-keys': { deviceSigner: async () => x.signer }, './enroll': x.mod, './connection': {}, './pins': x.pins,
    }, { Buffer, Object, URL, process })
    const frame = { url: 'file:///fixture/index.html?window=chat' }
    const navigation = new Map<string, () => void>()
    const sender = { mainFrame: frame, isDestroyed: () => false, send() {}, on(name: string, fn: () => void) { navigation.set(name, fn) } }
    let calledEnrollment = 0, minimized = false
    let retirementFence: 'none' | 'minimize' | 'navigate' = 'none'
    let statusRead: 'interrupted' | 'unregistered' | 'active' | 'retired' = 'unregistered'
    const launch = () => registerForkCloudService(account as never, {} as never, {} as never,
      () => [{ isDestroyed: () => false, isVisible: () => true, isMinimized: () => minimized, webContents: sender }] as never, [frame.url], undefined,
      bindOfficialPairing, outcome === 'success' ? async (_account, _window, intent, live) => {
        calledEnrollment++
        assert.equal(live(), true)
        if (intent.kind === 'composioConfirm') {
          navigation.get('did-start-navigation')!()
          assert.equal(live(), false)
          return 'unknown'
        }
        if (intent.kind === 'composioStatus' && statusRead === 'interrupted') {
          navigation.get('did-start-navigation')!()
          assert.equal(live(), false)
          return 'unregistered'
        }
        if (intent.kind === 'composioStatus' && statusRead === 'retired') {
          if (retirementFence === 'minimize') minimized = true
          if (retirementFence === 'navigate') navigation.get('did-start-navigation')!()
        }
        return statusRead === 'interrupted' ? 'unregistered' : statusRead
      } : undefined)
    let service = launch()
    try {
      assert.deepEqual([...handles.keys()], ['forkCloud:invoke'])
      const handle = handles.get('forkCloud:invoke')!
      const event = { sender, senderFrame: frame }
      const invoke = (intent: unknown) => handles.get('forkCloud:invoke')!(event, intent)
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
      if (outcome === 'interruptedPublication') x.failPublication()
      const confirmed = await service.invoke({ kind: 'confirm', attemptId: waiting.attemptId, code: waiting.code }, () => current)
      assert.equal(confirmed.state.kind, outcome === 'success' ? 'linked' : 'unknown')
      if (outcome === 'interruptedPublication') {
        service.dispose()
        service = launch()
        await invoke({ kind: 'discover' })
        const pending = await invoke({ kind: 'startRemote', computerId: x.cid })
        assert.equal(pending.recoveryPhase, 'publication')
        const reconciled = await invoke({ kind: 'reconcilePin', computerId: x.cid })
        assert.equal(reconciled.state.kind, 'unknown')
        assert.equal(reconciled.recoveryPhase, null)
        assert.equal((await x.pins.readPin(x.principal, x.cid))?.officialA2, true)
        assert.equal(started, 0)
        assert.equal(x.apiCalls('requestAccess'), 1)
        assert.equal(x.apiCalls('revealAccess'), 1)
        return
      }
      assert.equal((await x.pins.readPin(x.principal, x.cid))?.source, 'A2')
      await invoke({ kind: 'state' })
      await invoke({ kind: 'startRemote', computerId: x.cid })
      assert.equal(x.apiCalls('requestAccess'), 1)
      assert.equal(x.apiCalls('revealAccess'), 1)
      assert.equal(x.decisions(), 0)
      assert.equal(started, outcome === 'wrongDeployment' ? 0 : 1)
      assert.equal(stopped, started)
      assert.deepEqual(requests, outcome === 'wrongDeployment' ? [] : outcome === 'superseded' ? ['composioEnrollmentIdentity'] : ['composioEnrollmentIdentity', 'sessionAuthenticate'])
      if (outcome === 'success') {
        assert.equal((await invoke({ kind: 'state' })).composioAvailable, true)
        assert.equal((await invoke({ kind: 'composioConfirm', computerId: x.cid, hubKey: 'fixture' })).state.kind, 'notSent')
        assert.equal((await handle({ sender, senderFrame: { ...frame } }, { kind: 'composioConfirm', computerId: x.cid })).state.kind, 'notSent')
        assert.equal(calledEnrollment, 0)
        statusRead = 'interrupted'
        assert.equal((await invoke({ kind: 'composioStatus', computerId: x.cid })).composioEnrollment, 'refused')
        navigation.get('did-navigate')!()
        statusRead = 'unregistered'
        assert.equal((await invoke({ kind: 'composioStatus', computerId: x.cid })).composioEnrollment, 'unregistered')
        assert.equal((await invoke({ kind: 'composioConfirm', computerId: x.cid })).composioEnrollment, 'unknown')
        navigation.get('did-navigate')!()
        assert.equal((await invoke({ kind: 'composioConfirm', computerId: x.cid })).composioEnrollment, 'unknown')
        assert.equal(calledEnrollment, 3)
        assert.equal((await invoke({ kind: 'composioStatus', computerId: x.cid })).composioEnrollment, 'unknown')
        assert.equal((await invoke({ kind: 'composioPrepare', computerId: x.cid })).composioEnrollment, 'unknown')
        assert.equal(calledEnrollment, 4)
        statusRead = 'active'
        assert.equal((await invoke({ kind: 'composioStatus', computerId: x.cid })).composioEnrollment, 'active')
        assert.equal((await invoke({ kind: 'composioPrepare', computerId: x.cid })).composioEnrollment, 'active')
        assert.equal(calledEnrollment, 6)
        assert.equal((await invoke({ kind: 'composioConfirm', computerId: x.cid })).composioEnrollment, 'unknown')
        navigation.get('did-navigate')!()
        statusRead = 'retired'
        assert.equal((await invoke({ kind: 'composioStatus', context: 'fixture', generation: 1 })).state.kind, 'notSent')
        assert.equal((await invoke({ kind: 'composioConfirm' })).state.kind, 'notSent')
        assert.equal(calledEnrollment, 7)
        retirementFence = 'minimize'
        assert.equal((await invoke({ kind: 'composioStatus' })).composioEnrollment, 'refused')
        minimized = false
        assert.equal((await invoke({ kind: 'composioPrepare', computerId: x.cid })).composioEnrollment, 'unknown')
        accountSessionCurrent = false
        assert.equal((await invoke({ kind: 'composioStatus' })).composioEnrollment, 'unknown')
        accountSessionCurrent = true
        assert.equal((await invoke({ kind: 'composioStatus' })).composioEnrollment, 'retired')
        assert.equal(calledEnrollment, 8)
        assert.equal((await invoke({ kind: 'composioPrepare', computerId: x.cid })).composioEnrollment, 'refused')
        assert.equal(calledEnrollment, 9)
        retirementFence = 'navigate'
        assert.equal((await invoke({ kind: 'composioStatus' })).composioEnrollment, 'refused')
        navigation.get('did-navigate')!()
        assert.equal((await invoke({ kind: 'composioStatus' })).composioEnrollment, 'retired')
        assert.equal(calledEnrollment, 10)
      } else {
        assert.equal((await invoke({ kind: 'composioStatus', computerId: x.cid })).composioEnrollment, 'refused')
        assert.equal(calledEnrollment, 0)
      }
    } finally { service.dispose(); await x.clear() }
  })
}
