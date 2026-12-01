// Modified from Codync v2.20.3 (Apache-2.0, github.com/leepokai/Codync); see MODIFICACOES.md.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { trackBody, type AnalyticsEvent } from '../../shared/analytics.ts'
import { AnalyticsQueue } from './analytics-queue.ts'

const settle = () => new Promise((r) => setImmediate(r))

test('eventos esperam o Hub e saem na ordem quando ele responde', async () => {
  const queue = new AnalyticsQueue()
  const sent: AnalyticsEvent[] = []
  queue.track({ event: 'app_opened', at_login: false })
  queue.connect(async (e) => void sent.push(e))
  queue.track({ event: 'screen_viewed', screen: 'chat' })
  await settle()
  queue.connect(null)
  queue.track({ event: 'signed_out' })
  await settle()
  assert.deepEqual(sent, [{ event: 'app_opened', at_login: false }, { event: 'screen_viewed', screen: 'chat' }])
  queue.connect(async (e) => void sent.push(e))
  await settle()
  assert.deepEqual(sent.at(-1), { event: 'signed_out' })
})

test('Hub fora do ar: o evento fica para a próxima conexão; a fila tem limite', async () => {
  const queue = new AnalyticsQueue(2)
  queue.connect(async () => { throw new Error('offline') })
  queue.track({ event: 'window_opened' })
  queue.track({ event: 'signed_out' })
  queue.track({ event: 'voice_call_failed', engine: 'openai' })
  await settle()
  const sent: AnalyticsEvent[] = []
  queue.connect(async (e) => void sent.push(e))
  await settle()
  assert.deepEqual(sent, [{ event: 'signed_out' }, { event: 'voice_call_failed', engine: 'openai' }])
})

test('fila cheia durante um envio: só sai da fila o evento confirmado', async () => {
  const queue = new AnalyticsQueue(2)
  const sent: AnalyticsEvent[] = []
  let release = () => {}
  queue.connect((e) => new Promise((ok) => { sent.push(e); release = ok }))
  queue.track({ event: 'window_opened' })
  queue.track({ event: 'signed_out' })
  queue.track({ event: 'voice_call_failed', engine: 'openai' })
  release()
  await settle()
  release()
  await settle()
  release()
  await settle()
  assert.deepEqual(sent, [{ event: 'window_opened' }, { event: 'signed_out' }, { event: 'voice_call_failed', engine: 'openai' }])
})

test('um Hub novo conectado durante uma falha continua a fila', async () => {
  const queue = new AnalyticsQueue()
  let fail = () => {}
  queue.connect(() => new Promise((_, no) => { fail = () => no(new Error('offline')) }))
  queue.track({ event: 'window_opened' })
  const sent: AnalyticsEvent[] = []
  queue.connect(async (e) => void sent.push(e))
  fail()
  await settle()
  await settle()
  assert.deepEqual(sent, [{ event: 'window_opened' }])
})

test('track sends the event name and its properties, from the desktop app', () => {
  assert.deepEqual(trackBody({ event: 'sign_in_failed', provider: 'google', reason: 'timeout' }), {
    event: 'sign_in_failed', provider: 'google', reason: 'timeout', app: 'desktop',
  })
  assert.deepEqual(trackBody({ event: 'window_opened' }), { event: 'window_opened', app: 'desktop' })
})
