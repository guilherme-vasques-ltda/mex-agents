import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import test from 'node:test'
import { loadMainModule } from '../../shared/test-support/main-module.ts'
import type { AccountIntent, AccountResult } from './account-api.ts'
import { Channel, type CallResult } from './channel.ts'
import * as crypto from './crypto.ts'
import { attestComposioExecutionChannel, readActiveComposioContext } from './fork-composio-execution-channel.ts'

const { b64url, signerFromSeed, unb64url, verifyEd25519 } = crypto
const key = (byte: number) => b64url(new Uint8Array(32).fill(byte))

function fixture() {
  const signer = signerFromSeed(new Uint8Array(32).fill(7))
  const context = { environment: 'dev', ownerRef: 'owner_fixture', hubKey: key(1), workerRoot: key(2),
    pairedDeviceKey: b64url(signer.publicKey), deviceKey: key(3), ownerDigest: key(4), anchorGeneration: 1,
    pairingGeneration: 2, expiresAt: Date.now() + 90_000, signature: 'fixture' }
  const challenge = { challenge: key(5), localSpaceKey: key(6), hubKey: context.hubKey, hubGeneration: 3, deadline: Date.now() + 25_000 }
  const attestation = { kind: 'channel', environment: context.environment, ownerRef: context.ownerRef, deploymentId: 'deployment_fixture',
    manifestHash: 'a'.repeat(64), computerId: 'computer_fixture', grantId: 'grant_fixture', hostTransportKey: key(8),
    hubKey: context.hubKey, hubGeneration: challenge.hubGeneration, pairedDeviceKey: context.pairedDeviceKey,
    anchorGeneration: context.anchorGeneration, pairingGeneration: context.pairingGeneration, localSpaceKey: challenge.localSpaceKey,
    spaceId: '', challenge: challenge.challenge, credentialDigest: '', issuedAt: Date.now(), expiresAt: challenge.deadline,
    signature: b64url(new Uint8Array(64).fill(9)) }
  const calls: unknown[][] = []
  const requests: AccountIntent[] = []
  const state = { live: true, reply: { kind: 'ok', value: { attestation } } as AccountResult, ack: {} as unknown, afterWorker: () => {} }
  const run = () => attestComposioExecutionChannel({
    signer, context, hubGeneration: 3, localSpaceId: 'space-fixture', current: () => state.live,
    api: { async execute(intent) { requests.push(intent); state.afterWorker(); return state.reply } },
    channel: { isOpen: true, async call(method, body, _timeout, authorize): Promise<CallResult> {
      assert.equal(authorize?.(), true)
      calls.push([method, body])
      return { kind: 'ok', value: calls.length === 1 ? challenge : state.ack }
    } },
  })
  return { run, calls, requests, challenge, context, attestation, state, signer }
}

test('envia só os dois quadros dedicados e assina o transcript exato para o Worker', async () => {
  const f = fixture()
  assert.equal(await f.run(), true)
  assert.deepEqual(f.calls, [
    ['composioExecutionChallenge', { localSpaceId: 'space-fixture' }],
    ['composioExecutionAuthorize', { attestation: f.attestation }],
  ])
  assert.equal(f.requests.length, 1)
  const { kind, signature, ...challenge } = f.requests[0] as Extract<AccountIntent, { kind: 'composioExecutionAuthorization' }>
  assert.equal(kind, 'composioExecutionAuthorization')
  assert.deepEqual(challenge, f.challenge)
  const message = Buffer.from(['mexerica-composio-execution-channel-device-v1', f.context.environment, f.context.ownerRef,
    challenge.hubKey, challenge.hubGeneration, challenge.challenge, challenge.localSpaceKey, challenge.deadline].join('\0'))
  assert.equal(verifyEd25519(f.signer.publicKey, unb64url(signature, 64)!, message), true)
})

test('desafio vencido, geração divergente e sessão trocada fecham sem reapresentar pedido', async () => {
  for (const fields of [{ hubGeneration: 4 }, { deadline: Date.now() - 1 }, { deadline: Date.now() + 60_000 }]) {
    const f = fixture()
    Object.assign(f.challenge, fields)
    assert.equal(await f.run(), false)
    assert.equal(f.requests.length, 0)
    assert.equal(f.calls.length, 1)
  }
  const f = fixture()
  f.state.afterWorker = () => { f.state.live = false }
  assert.equal(await f.run(), false)
  assert.equal(f.requests.length, 1)
  assert.equal(f.calls.length, 1)
})

test('resposta incerta, atestado estranho e resposta que não seja ack nunca habilitam a via', async () => {
  const lost = fixture()
  lost.state.reply = { kind: 'unknown' }
  assert.equal(await lost.run(), false)
  assert.equal(lost.requests.length, 1)
  assert.equal(lost.calls.length, 1)
  const changed = fixture()
  changed.attestation.credentialDigest = key(1)
  assert.equal(await changed.run(), false)
  assert.equal(changed.calls.length, 1)
  const badAck = fixture()
  badAck.state.ack = { session: 'fixture' }
  assert.equal(await badAck.run(), false)
  assert.equal(badAck.calls.length, 2)
})

test('timeout dedicado não cifra cancelamento, mas RPC comum mantém o quadro', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const keys = { d2h: new Uint8Array(32).fill(11), h2d: new Uint8Array(32).fill(12) }
  const frames: unknown[] = []
  const makeChannel = () => new Channel(keys, { send({ c, d }) {
    frames.push(JSON.parse(new TextDecoder().decode(crypto.openFrame(keys.d2h, c, d).chunk)))
  } })
  for (const phase of ['challenge', 'authorize']) {
    frames.length = 0
    const f = fixture()
    const channel = makeChannel()
    const result = attestComposioExecutionChannel({
      ...f, channel, current: () => true, hubGeneration: 3, localSpaceId: 'space-fixture',
      api: { async execute(intent) { f.requests.push(intent); return f.state.reply } },
    })
    const challengeFrame = { id: 1, m: 'composioExecutionChallenge', b: { localSpaceId: 'space-fixture' } }
    assert.deepEqual(frames, [challengeFrame])
    if (phase === 'authorize') {
      const bytes = new TextEncoder().encode(JSON.stringify({ id: 1, ok: f.challenge }))
      channel.receive({ c: 0, d: crypto.sealFrame(keys.h2d, 0, true, bytes) })
      await Promise.resolve()
      await Promise.resolve()
      assert.deepEqual(frames, [challengeFrame,
        { id: 2, m: 'composioExecutionAuthorize', b: { attestation: f.attestation } }])
    }
    t.mock.timers.tick(10_000)
    assert.equal(await result, false)
    assert.equal(frames.length, phase === 'challenge' ? 1 : 2)
    assert.equal(f.requests.length, phase === 'challenge' ? 0 : 1)
  }
  frames.length = 0
  const common = makeChannel().call('health', null, 1)
  t.mock.timers.tick(1)
  assert.deepEqual(await common, { kind: 'unknown', reason: 'timeout' })
  assert.deepEqual(frames, [{ id: 1, m: 'health', b: null }, { id: 1, cancel: true }])
})

test('contexto de execução exige assinatura administrativa e inscrição ativa da mesma chave', async () => {
  const admin = signerFromSeed(new Uint8Array(32).fill(17))
  const installed = { adminRoot: b64url(admin.publicKey), workerRoot: key(2), environment: 'dev', owner: 'owner-fixture',
    deploymentId: 'fixture', manifestHash: 'a'.repeat(64), computerId: 'hub-fixture', grantId: 'grant-fixture',
    hostTransportKey: key(8), pairedDeviceKey: key(7), deviceKey: key(3) }
  const publicContext = { deploymentId: installed.deploymentId, manifestHash: installed.manifestHash,
    computerId: installed.computerId, grantId: installed.grantId, hostTransportKey: installed.hostTransportKey,
    hubKey: key(1), workerRoot: installed.workerRoot }
  const record = { environment: 'dev', ownerRef: 'owner-ref', pairedDeviceKey: installed.pairedDeviceKey, deviceKey: installed.deviceKey,
    ownerDigest: createHash('sha256').update('mexerica-composio-owner-v2\0owner-fixture').digest('base64url'),
    anchorGeneration: 1, pairingGeneration: 2, expiresAt: Date.now() + 90_000 }
  const sign = (domain: string, fields: (string | number)[]) => b64url(admin.sign(Buffer.from([domain, ...fields].join('\0'))))
  const context = { ...publicContext, contextSignature: sign('mexerica-composio-context-v1', [...Object.values(publicContext), ...Object.values(record)]),
    pairingRecord: { ...record, signature: sign('mexerica-composio-pairing-record-v2', Object.values(record)) } }
  const active = { kind: 'active', hubKey: publicContext.hubKey, hubGeneration: 3 }
  const read = (state: unknown, value = context) => readActiveComposioContext({ async execute(intent) {
    if (intent.kind === 'health') return { kind: 'ok', value: {} }
    assert.equal(intent.kind, 'composioEnrollmentContext')
    return { kind: 'ok', value: { context: value, state } }
  } }, installed, () => true)
  assert.equal((await read(active))?.hubGeneration, 3)
  assert.equal(await read({ ...active, kind: 'revoked' }), null)
  assert.equal(await read({ ...active, hubKey: key(5) }), null)
  assert.equal(await read(active, { ...context, contextSignature: context.pairingRecord.signature }), null)
})

test('a requisição HTTPS leva o JWT só no header do Worker e perde admissão se a sessão mudar', async () => {
  const f = fixture()
  assert.equal(await f.run(), true)
  const emitted: { url: string; options: RequestInit }[] = []
  let current = true, invalidateOnToken = false
  const { AccountApi } = loadMainModule<typeof import('./account-api.ts')>('fork-cloud/account-api', {
    './crypto': crypto, './device-keys': {}, './pins': { matchesDeployment: () => true },
  }, { Buffer, URL, fetch: async (url: URL, options: RequestInit) => {
    emitted.push({ url: url.href, options })
    return Response.json({})
  } })
  const api = new AccountApi({
    seal: { epoch: 1, userId: 'fixture', sessionId: 'fixture' }, namespace: 'fixture',
    deployment: { deploymentId: 'fixture', env: 'dev', issuer: 'https://issuer.example.invalid',
      origin: 'https://cloud.example.invalid', manifestHash: 'a'.repeat(64) },
    current: () => current,
    async token() { if (invalidateOnToken) current = false; return 'fixture-session' },
  })
  assert.equal((await api.execute(f.requests[0])).kind, 'unavailable')
  assert.equal((await api.execute({ kind: 'health' })).kind, 'ok')
  assert.equal((await api.execute(f.requests[0])).kind, 'ok')
  assert.equal(emitted.length, 2)
  const post = emitted[1]
  const headers = new Headers(post.options.headers)
  assert.equal(post.url, 'https://cloud.example.invalid/v1/composio/execution-authorizations')
  assert.equal(post.options.method, 'POST')
  assert.equal(post.options.redirect, 'error')
  assert.equal(headers.get('Authorization'), 'Bearer fixture-session')
  assert.equal(headers.get('Mexerica-Composio-Device'), (f.requests[0] as { signature: string }).signature)
  assert.deepEqual(JSON.parse(String(post.options.body)), f.challenge)
  invalidateOnToken = true
  assert.equal((await api.execute(f.requests[0])).kind, 'notSent')
  assert.equal(emitted.length, 2)
})
