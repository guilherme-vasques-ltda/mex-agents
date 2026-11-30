import assert from 'node:assert/strict'
import { test } from 'node:test'
import { codigoDaLeitura, conferirFio, conferirLista, conferirStatus, HubMailInboxGateway } from './mail-inbox-hub.ts'

test('leitura real: só os métodos do Hub, sem Space no corpo, e o cursor opaco volta como veio', async () => {
  const pedidos: [string, unknown][] = []
  const respostas: Record<string, unknown> = {
    donnaMailManagerInbox: { state: 'ready', mailboxes: [{ mailboxId: 'cx', label: 'Caixa' }] },
    donnaMailManagerThreads: { threads: [{ threadId: 'h1', subject: null, lastMessageAt: null, snippet: 'x' }], nextCursor: 'c1', empty: false },
    donnaMailManagerThread: { threadId: 'h1', subject: 'Oi', truncated: false, messages: [{ messageId: 'm0', fromDisplay: null, fromDomain: 'exemplo.example.invalid', sentAt: null, bodyText: 'corpo' }] },
  }
  const gw = new HubMailInboxGateway(() => ({ async call<T>(method: string, body?: unknown) { pedidos.push([method, body]); return respostas[method] as T } }))
  assert.deepEqual(await gw.status('qualquer'), { state: 'ready', mailboxes: [{ mailboxId: 'cx', label: 'Caixa' }] })
  assert.deepEqual(await gw.listThreads('s', 'cx'), { threads: [{ threadId: 'h1', subject: null, lastMessageAt: '' }], nextCursor: 'c1' })
  await gw.listThreads('s', 'cx', 'c1')
  assert.equal((await gw.openThread('s', 'cx', 'h1')).messages[0]!.sentAt, '')
  assert.deepEqual(pedidos, [
    ['donnaMailManagerInbox', {}],
    ['donnaMailManagerThreads', { mailboxId: 'cx' }],
    ['donnaMailManagerThreads', { mailboxId: 'cx', cursor: 'c1' }],
    ['donnaMailManagerThread', { mailboxId: 'cx', thread: 'h1' }],
  ])
})

test('erros do Hub viram códigos fixos; formato estranho é indisponível, nunca lista vazia', async () => {
  assert.deepEqual(codigoDaLeitura(new Error('cursor_invalid: leitura do Mail Manager indisponível.')), { code: 'cursor_invalid' })
  assert.deepEqual(codigoDaLeitura(new Error('Error: reconnect_required: x')), { code: 'reconnect_required' })
  assert.deepEqual(codigoDaLeitura(new Error('outra coisa')), { code: 'unavailable' })
  assert.throws(() => conferirStatus({ state: 'ready' }), { code: 'unavailable' })
  assert.throws(() => conferirLista({ threads: [{ threadId: 1 }], nextCursor: null }), { code: 'unavailable' })
  assert.throws(() => conferirFio({ threadId: 'h', subject: null, truncated: false, messages: [{ messageId: 'm', bodyText: 3 }] }), { code: 'unavailable' })
  const semCliente = new HubMailInboxGateway(() => null)
  await assert.rejects(semCliente.status(''), { code: 'unavailable' })
  const falha = new HubMailInboxGateway(() => ({ async call() { throw new Error('access_denied: x') } }))
  await assert.rejects(falha.listThreads('', 'cx'), { code: 'access_denied' })
})

test('corpo encurtado avisa no fio e anexos chegam só com nome e tipo', () => {
  const fio = conferirFio({ threadId: 'h', subject: null, truncated: false, messages: [
    { messageId: 'm0', fromDisplay: null, fromDomain: null, sentAt: null, bodyText: 'a', truncated: true, attachments: [{ name: 'nota.pdf', mimeType: 'application/pdf' }] },
  ] })
  assert.equal(fio.truncated, true)
  assert.deepEqual(fio.messages[0]!.attachments, [{ name: 'nota.pdf', mimeType: 'application/pdf' }])
  assert.throws(() => conferirFio({ threadId: 'h', subject: null, truncated: false, messages: [{ messageId: 'm', fromDisplay: null, fromDomain: null, sentAt: null, bodyText: '', attachments: 'x' }] }), { code: 'unavailable' })
  assert.throws(() => conferirFio({ threadId: 'h', subject: null, truncated: false, messages: [{ messageId: 'm', fromDisplay: null, fromDomain: null, sentAt: null, bodyText: '', truncated: 'sim' }] }), { code: 'unavailable' })
})
