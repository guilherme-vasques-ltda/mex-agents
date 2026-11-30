import assert from 'node:assert/strict'
import test from 'node:test'
import { openEnrollmentSession } from './fork-composio-enrollment-channel.ts'
import type { CallResult } from './channel.ts'

const ok = (value: unknown): CallResult => ({ kind: 'ok', value })
const response = () => ({
  hostId: 'hub-fixture', userId: 'owner-fixture', role: 'owner', workspaceEpoch: 2, expiresAt: Date.now() + 30_000,
})

function fixture(identity: unknown, session: unknown, afterToken = () => {}) {
  const calls: unknown[][] = []
  const channel = {
    isOpen: true,
    async call(method: string, body: unknown): Promise<CallResult> {
      calls.push([method, body])
      return ok(identity)
    },
    async callWithPossession(hostId: string, method: string, body: unknown, _timeout: number, authorized: () => boolean): Promise<CallResult> {
      if (!authorized()) return { kind: 'notSent', reason: 'notReady' }
      calls.push([hostId, method, body])
      return ok(session)
    },
  }
  const open = () => openEnrollmentSession(channel, 'owner-fixture', async () => {
    afterToken()
    return 'fixture'
  }, () => true)
  return { calls, channel, open }
}

test('recusa identidade ausente e divergência com a sessão autenticada', async () => {
  for (const identity of [{}, { hostId: '' }, { hostId: 'hub-fixture', extra: 1 }]) {
    const invalid = fixture(identity, response(), () => assert.fail('não pode obter o token'))
    assert.equal(await invalid.open(), null)
    assert.equal(invalid.calls.length, 1)
  }
  for (const session of [{ ...response(), hostId: 'outro-hub' }, { ...response(), hostId: undefined },
    { ...response(), userId: 'outra-conta' }, { ...response(), role: 'member' }, { ...response(), expiresAt: 0 }]) {
    const invalid = fixture({ hostId: 'hub-fixture' }, session)
    assert.equal(await invalid.open(), null)
    assert.equal(invalid.calls.length, 2)
  }
})

test('sessão restrita só encaminha desafio e confirmação e não sobrevive à troca do canal', async () => {
  const f = fixture({ hostId: 'hub-fixture' }, response())
  const session = await f.open()
  assert.ok(session)
  assert.deepEqual(Object.keys(session).sort(), ['authorized', 'challenge', 'confirm'])
  await session.challenge()
  await session.confirm('nonce-fixture', 'assinatura-fixture')
  f.channel.isOpen = false
  assert.deepEqual(await session.confirm('nonce-fixture', 'assinatura-fixture'), { kind: 'notSent', reason: 'notReady' })
  assert.deepEqual(f.calls, [
    ['composioEnrollmentIdentity', {}],
    ['hub-fixture', 'sessionAuthenticate', { hostId: 'hub-fixture', sessionToken: 'fixture' }],
    ['hub-fixture', 'composioEnrollmentChallenge', { workspaceEpoch: 2 }],
    ['hub-fixture', 'composioEnrollmentConfirm', { workspaceEpoch: 2, nonce: 'nonce-fixture', deviceSignature: 'assinatura-fixture' }],
  ])
})
