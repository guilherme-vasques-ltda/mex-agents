import assert from 'node:assert/strict'
import { createHash, generateKeyPairSync, sign, verify } from 'node:crypto'
import { promises as fs } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { confirmEnrollment } from './fork-composio-enrollment-confirmation.ts'
import { enrollManagedHub } from './fork-composio-enrollment-flow.ts'
import { enrollmentJournal } from './fork-composio-enrollment-journal.ts'
import type { AccountIntent } from './account-api.ts'
import type { CallResult } from './channel.ts'
import { enrollmentDeviceTranscript, verifyEnrollmentChallenge, verifyEnrollmentContext } from './fork-composio-enrollment-proof.ts'

const keys = () => {
  const key = generateKeyPairSync('ed25519')
  return { ...key, raw: (key.publicKey.export({ format: 'jwk' }) as { x: string }).x }
}
const bytes = (domain: string, fields: readonly (string | number)[]) => Buffer.from([domain, ...fields].join('\0'))

test('vínculo fora do desafio prende manifesto, titular, concessão e as chaves independentes', async t => {
  const admin = keys(), worker = keys(), hub = keys(), device = keys(), paired = keys(), transport = keys()
  const installed = { adminRoot: admin.raw, workerRoot: worker.raw, environment: 'test', owner: 'owner-fixture',
    deploymentId: 'fixture', manifestHash: 'a'.repeat(64), computerId: 'hub-fixture', grantId: 'grant-fixture',
    hostTransportKey: transport.raw, pairedDeviceKey: paired.raw, deviceKey: device.raw }
  const publicContext = { deploymentId: installed.deploymentId, manifestHash: installed.manifestHash,
    computerId: installed.computerId, grantId: installed.grantId, hostTransportKey: transport.raw, hubKey: hub.raw, workerRoot: worker.raw }
  const record = { environment: installed.environment, ownerRef: 'owner-ref', pairedDeviceKey: paired.raw, deviceKey: device.raw,
    ownerDigest: createHash('sha256').update('mexerica-composio-owner-v2\0owner-fixture').digest('base64url'),
    anchorGeneration: 1, pairingGeneration: 2, expiresAt: 10_000 }
  const pairingRecord = { ...record, signature: sign(null, bytes('mexerica-composio-pairing-record-v2', Object.values(record)), admin.privateKey).toString('base64url') }
  const contextSignature = sign(null, bytes('mexerica-composio-context-v1', [...Object.values(publicContext), ...Object.values(record)]), admin.privateKey).toString('base64url')
  const input = { ...publicContext, contextSignature, pairingRecord }
  const context = verifyEnrollmentContext(input, installed, 100)
  assert.ok(context)
  assert.equal(verifyEnrollmentContext(input, { ...installed, owner: 'other-fixture' }, 100), null)
  assert.equal(verifyEnrollmentContext(input, { ...installed, manifestHash: 'b'.repeat(64) }, 100), null)
  assert.equal(verifyEnrollmentContext(input, { ...installed, grantId: 'other-grant' }, 100), null)
  assert.equal(verifyEnrollmentContext({ ...input, hubKey: keys().raw }, installed, 100), null)
  assert.equal(verifyEnrollmentContext(input, installed, 10_000), null)

  const challenge = { environment: record.environment, ownerRef: record.ownerRef, hubKey: hub.raw, deviceKey: device.raw,
    anchorGeneration: 1, pairingGeneration: 2, operation: 'create', revokedGeneration: 0,
    nonce: Buffer.alloc(32, 7).toString('base64url'), issuedAt: 200, expiresAt: 5_000 }
  const fields = Object.values(challenge)
  const envelope = { challenge, pairingRecord,
    workerSignature: sign(null, bytes('mexerica-composio-enroll-worker-v2', fields), worker.privateKey).toString('base64url') }
  const verified = verifyEnrollmentChallenge(envelope, context, 200)
  assert.ok(verified)
  const proof = sign(null, enrollmentDeviceTranscript(verified)!, device.privateKey)
  assert.equal(enrollmentDeviceTranscript({ ...verified }), undefined)
  assert.equal(verifyEnrollmentChallenge(envelope, { ...context }, 200), null)
  assert.ok(verify(null, bytes('mexerica-composio-enroll-device-v2', fields), device.publicKey, proof))
  assert.equal(verified.verifyHub(proof.toString('base64url')), false)
  assert.ok(verified.verifyHub(sign(null, bytes('mexerica-composio-enroll-hub-v2', fields), hub.privateKey).toString('base64url')))
  assert.equal(verifyEnrollmentChallenge(envelope, context, 5_000), null)
  assert.equal(verifyEnrollmentChallenge({ ...envelope, challenge: { ...challenge, pairingGeneration: 3 } }, context, 200), null)
  assert.equal(verifyEnrollmentChallenge({ ...envelope, pairingRecord: { ...pairingRecord, signature: contextSignature } }, context, 200), null)

  let current = true, signatures = 0, submissions = 0
  const send = {
    authorized: () => current,
    challenge: async (): Promise<CallResult> => ({ kind: 'ok', value: envelope }),
    confirm: async (): Promise<CallResult> => {
      submissions++
      throw new Error('fixture: perda da resposta após envio')
    },
  }
  const signDevice = async () => { signatures++; return proof.toString('base64url') }
  assert.deepEqual(await confirmEnrollment(send, context, async () => false, signDevice, () => 200), { kind: 'cancelled' })
  assert.deepEqual(await confirmEnrollment(send, context, async () => { current = false; return true }, signDevice, () => 200), { kind: 'refused' })
  assert.equal(signatures, 0)
  assert.equal(submissions, 0)
  current = true
  assert.deepEqual(await confirmEnrollment(send, context, async () => true, signDevice, () => 200), { kind: 'unknown' })
  assert.equal(signatures, 1)
  assert.equal(submissions, 1)

  const deviceSignature = proof.toString('base64url')
  const hubSignature = sign(null, bytes('mexerica-composio-enroll-hub-v2', fields), hub.privateKey).toString('base64url')
  const roundTrip = { ...send, confirm: async (nonce: string, signature: string): Promise<CallResult> => {
    assert.equal(nonce, challenge.nonce)
    assert.equal(signature, deviceSignature)
    return { kind: 'ok', value: { hubSignature } }
  } }
  assert.deepEqual(await confirmEnrollment(roundTrip, context, async (operation, hubKey) => {
    assert.equal(operation, 'create')
    assert.equal(hubKey, hub.raw)
    return true
  }, signDevice, () => 200), { kind: 'confirmed', nonce: challenge.nonce, deviceSignature, hubSignature })

  const calls: AccountIntent['kind'][] = []
  const root = await fs.mkdtemp(join(tmpdir(), 'enrollment-proof-'))
  t.after(() => fs.rm(root, { recursive: true, force: true }))
  const first = enrollmentJournal(root, 'a'.repeat(64))
  const second = enrollmentJournal(root, 'b'.repeat(64))
  let workerState: object = { kind: 'unregistered' }
  let workerContext: object = input
  const attempt: Parameters<typeof enrollManagedHub>[0] = {
    installed, current: () => true, recheckKey: async () => device.raw, now: () => 200,
    confirmNative: async () => true, sign: signDevice, journal: first,
    withChannel: async (raw, action) => {
      assert.deepEqual(JSON.parse(raw), envelope)
      return action(roundTrip)
    },
    api: { async execute(intent) {
      calls.push(intent.kind)
      switch (intent.kind) {
        case 'health': return { kind: 'ok', value: {} }
        case 'composioEnrollmentContext':
          return { kind: 'ok', value: { context: workerContext, state: workerState } }
        case 'composioEnrollmentChallenge': return { kind: 'ok', value: envelope }
        case 'composioEnrollmentConfirm':
          assert.deepEqual(intent, { kind: 'composioEnrollmentConfirm', nonce: challenge.nonce, deviceSignature, hubSignature })
          workerState = { kind: 'active', hubKey: hub.raw, hubGeneration: 1 }
          return { kind: 'unknown' }
        default: assert.fail()
      }
    } },
  }
  const before = signatures
  assert.deepEqual(await enrollManagedHub({ ...attempt, confirmNative: async () => false }, 'confirm'), { kind: 'cancelled' })
  assert.equal(await first.read(), null)
  assert.deepEqual(await enrollManagedHub({ ...attempt, journal: { ...first, begin: async () => {
    throw new Error('fixture: falha ao persistir')
  } } }, 'confirm'), { kind: 'refused' })
  assert.equal(signatures, before)
  assert.equal(await first.read(), null)
  assert.ok(!calls.splice(0).includes('composioEnrollmentConfirm'))

  assert.deepEqual(await enrollManagedHub({ ...attempt, withChannel: async (_raw, action) => action(send) }, 'confirm'), { kind: 'unknown' })
  assert.deepEqual(calls.splice(0), ['health', 'composioEnrollmentContext', 'composioEnrollmentChallenge', 'composioEnrollmentContext'])
  const [file] = await fs.readdir(root)
  const disk = await fs.readFile(join(root, file), 'utf8')
  assert.match(disk, /^\{"context":"[0-9a-f]{64}","generation":1\}$/)
  assert.deepEqual(await enrollManagedHub({ ...attempt, journal: second }, 'status'), { kind: 'unregistered' })
  assert.equal(await second.read(), null)
  const resumed = { ...attempt, journal: enrollmentJournal(root, 'a'.repeat(64)) }
  calls.length = 0
  assert.deepEqual(await enrollManagedHub(resumed, 'confirm'), { kind: 'unknown' })
  assert.deepEqual(calls, [])
  const active = { kind: 'active', hubKey: hub.raw, hubGeneration: 1 }
  for (const state of [{ kind: 'unregistered' }, { ...active, kind: 'revoked' }, { ...active, hubKey: worker.raw },
    { ...active, hubGeneration: 2 }, { ...active, extra: true }]) {
    workerState = state
    assert.deepEqual(await enrollManagedHub(resumed, 'status'), { kind: 'unknown' })
  }
  workerState = active
  workerContext = { ...input, contextSignature: pairingRecord.signature }
  assert.deepEqual(await enrollManagedHub(resumed, 'status'), { kind: 'unknown' })
  const newContext = { ...publicContext, grantId: 'another-grant' }
  workerContext = { ...input, ...newContext, contextSignature: sign(null,
    bytes('mexerica-composio-context-v1', [...Object.values(newContext), ...Object.values(record)]), admin.privateKey).toString('base64url') }
  assert.deepEqual(await enrollManagedHub({ ...resumed, installed: { ...installed, grantId: newContext.grantId } }, 'status'), { kind: 'unknown' })
  workerContext = input
  assert.deepEqual(await enrollManagedHub({ ...resumed, journal: { ...resumed.journal, resolve: async () => {
    throw new Error('fixture: falha ao remover a marca')
  } } }, 'status'), { kind: 'unknown' })
  assert.equal(await fs.readFile(join(root, file), 'utf8'), disk)
  const renewed = { ...record, expiresAt: 20_000 }
  workerContext = { ...input, contextSignature: sign(null,
    bytes('mexerica-composio-context-v1', [...Object.values(publicContext), ...Object.values(renewed)]), admin.privateKey).toString('base64url'),
  pairingRecord: { ...renewed, signature: sign(null, bytes('mexerica-composio-pairing-record-v2', Object.values(renewed)), admin.privateKey).toString('base64url') } }
  assert.deepEqual(await enrollManagedHub(resumed, 'status'), { kind: 'active', hubGeneration: 1 })
  assert.equal(await first.read(), null)
  assert.ok(calls.splice(0).every(call => ['health', 'composioEnrollmentContext'].includes(call)))

  workerState = { kind: 'unregistered' }
  workerContext = input
  assert.deepEqual(await enrollManagedHub(attempt, 'confirm'), { kind: 'active', hubGeneration: 1 })
  assert.deepEqual(calls.splice(0), ['health', 'composioEnrollmentContext', 'composioEnrollmentChallenge', 'composioEnrollmentConfirm', 'composioEnrollmentContext'])
  assert.equal(await first.read(), null)
})
