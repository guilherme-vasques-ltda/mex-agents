import assert from 'node:assert/strict'
import { createHash, generateKeyPairSync, sign, verify } from 'node:crypto'
import test from 'node:test'
import { confirmEnrollment } from './fork-composio-enrollment-confirmation.ts'
import { enrollManagedHub } from './fork-composio-enrollment-flow.ts'
import type { AccountIntent } from './account-api.ts'
import type { CallResult } from './channel.ts'
import { enrollmentDeviceTranscript, verifyEnrollmentChallenge, verifyEnrollmentContext } from './fork-composio-enrollment-proof.ts'

const keys = () => {
  const key = generateKeyPairSync('ed25519')
  return { ...key, raw: (key.publicKey.export({ format: 'jwk' }) as { x: string }).x }
}
const bytes = (domain: string, fields: readonly (string | number)[]) => Buffer.from([domain, ...fields].join('\0'))

test('vínculo fora do desafio prende manifesto, titular, concessão e as chaves independentes', async () => {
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
  let workerCommitted = false
  const attempt: Parameters<typeof enrollManagedHub>[0] = {
    installed, current: () => true, recheckKey: async () => device.raw, now: () => 200,
    confirmNative: async () => true, sign: signDevice,
    withChannel: async (raw, action) => {
      assert.deepEqual(JSON.parse(raw), envelope)
      return action(roundTrip)
    },
    api: { async execute(intent) {
      calls.push(intent.kind)
      switch (intent.kind) {
        case 'health': return { kind: 'ok', value: {} }
        case 'composioEnrollmentContext':
          return { kind: 'ok', value: { context: input, state: workerCommitted
            ? { kind: 'active', hubKey: hub.raw, hubGeneration: 1 } : { kind: 'unregistered' } } }
        case 'composioEnrollmentChallenge': return { kind: 'ok', value: envelope }
        case 'composioEnrollmentConfirm':
          assert.deepEqual(intent, { kind: 'composioEnrollmentConfirm', nonce: challenge.nonce, deviceSignature, hubSignature })
          workerCommitted = true
          return { kind: 'unknown' }
        default: assert.fail()
      }
    } },
  }
  assert.deepEqual(await enrollManagedHub({ ...attempt, withChannel: async (_raw, action) => action(send) }, 'confirm'), { kind: 'unknown' })
  assert.deepEqual(calls.splice(0), ['health', 'composioEnrollmentContext', 'composioEnrollmentChallenge', 'composioEnrollmentContext'])
  assert.deepEqual(await enrollManagedHub(attempt, 'confirm'), { kind: 'active', hubGeneration: 1 })
  assert.deepEqual(calls.splice(0), ['health', 'composioEnrollmentContext', 'composioEnrollmentChallenge', 'composioEnrollmentConfirm', 'composioEnrollmentContext'])
  assert.deepEqual(await enrollManagedHub(attempt, 'status'), { kind: 'active', hubGeneration: 1 })
  assert.deepEqual(calls, ['health', 'composioEnrollmentContext'])
})
