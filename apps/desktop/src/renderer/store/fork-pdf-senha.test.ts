// PDF com senha anexado: o envio espera o diálogo, a senha vai só ao `unlockUpload` e não fica no BotStore.
import assert from 'node:assert/strict'
import test from 'node:test'
import { setImmediate as tick } from 'node:timers/promises'
import { runInNewContext } from 'node:vm'
import { buildSync } from 'esbuild'
import type { Computer } from '../../shared/models'
import type { HostTransport } from '../client/host-client'

const bundle = buildSync({
  stdin: {
    contents: `export { BotStore } from './store/bot-store'; export { normalizeBot } from '../shared/models'; export { pdfSenha } from './store/fork-pdf-senha'`,
    resolveDir: new URL('../', import.meta.url).pathname, loader: 'ts',
  },
  bundle: true, platform: 'node', format: 'cjs', write: false, alias: { '@shared': new URL('../../shared', import.meta.url).pathname }, loader: { '.css': 'empty' }, define: { 'process.env.NODE_ENV': '"production"' },
})
const settle = async () => { for (let i = 0; i < 12; i++) await tick() }
const bridge: unknown = new Proxy(function () {}, { get: (_t, key) => key === 'then' ? undefined : bridge, apply: () => bridge })
const SENHA = 'senha-ficticia-42'

async function abrir(espera: Promise<void> = Promise.resolve(), perdida = false) {
  const calls: { method: string; body: Record<string, unknown> }[] = []
  let tentativas = 0
  const transport: HostTransport = {
    async call(method, raw) {
      const body = raw as Record<string, unknown>
      calls.push({ method, body })
      switch (method) {
        case 'hello': return { version: '2.20.3', minApp: '2.20.1', name: 'Fixture', backends: [] }
        case 'upload': return body.done ? { attachment: { id: body.uploadId }, needsPassword: String(body.name).endsWith('.pdf') } : null
        case 'unlockUpload':
          await espera
          if (perdida) throw new Error('request timed out')
          if (++tentativas > 2) throw new Error('too many password attempts; wait a few minutes')
          return { code: body.password === SENHA ? 'lido' : 'senha_incorreta', needsPassword: body.password !== SENHA }
        case 'send':
          return { entry: { id: 'e-1', seq: 1, botId: 'byte', rev: 11, kind: 'user', turn: 1, createdAt: 1, updatedAt: 1, data: { text: body.text, status: 'sent', clientNonce: body.clientNonce } } }
        default: return {}
      }
    },
    stream(_path, onData) {
      queueMicrotask(() => onData(JSON.stringify({ type: 'hello', hostId: 'hub', rev: 1, usage: { providers: [] } })))
      return () => {}
    },
  }
  const module = { exports: {} }
  runInNewContext(bundle.outputFiles[0]!.text, {
    module, queueMicrotask, URLSearchParams, Date, setTimeout, clearTimeout, crypto, btoa, Uint8Array,
    localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
    document: { documentElement: {}, body: { setAttribute() {} } },
    window: { addEventListener() {}, codync: Object.assign(Object.create(bridge as object), { appVersion: '2.20.3', platform: 'darwin' }), location: { search: '' } },
  })
  const exp = module.exports as {
    BotStore: typeof import('./bot-store').BotStore; normalizeBot: typeof import('../../shared/models').normalizeBot
    pdfSenha: typeof import('./fork-pdf-senha').pdfSenha
  }
  const store = new exp.BotStore({ id: 'mac', name: 'Mac', signKey: '', urls: [] } as Computer, true, () => transport)
  store.start()
  await settle()
  store.bots.set('byte', exp.normalizeBot({ id: 'byte', name: 'Byte', backend: 'codex' }))
  const enviados = () => calls.filter((c) => c.method === 'send')
  return { store, calls, enviados, pdfSenha: exp.pdfSenha }
}

const arquivo = (name: string) => ({ id: crypto.randomUUID(), name, data: new Uint8Array([37, 80, 68, 70]) })

test('PDF com senha: o envio espera a senha certa, que vai só ao unlockUpload e não fica na loja', async () => {
  const { store, calls, enviados, pdfSenha } = await abrir()
  try {
    store.send('leia o extrato', 'byte', { files: [arquivo('extrato.pdf')] })
    await settle()
    assert.equal(pdfSenha.atual?.nome, 'extrato.pdf')
    assert.equal(enviados().length, 0, 'a mensagem espera o diálogo')
    assert.equal(await pdfSenha.enviar('senha-errada'), 'errada')
    assert.equal(pdfSenha.atual?.nome, 'extrato.pdf', 'senha errada mantém o diálogo')
    assert.equal(await pdfSenha.enviar(SENHA), 'aberto')
    await settle()
    assert.equal(pdfSenha.atual, null)
    assert.equal(enviados().length, 1)
    const comSenha = calls.filter((c) => JSON.stringify(c.body).includes(SENHA))
    assert.deepEqual(comSenha.map((c) => c.method), ['unlockUpload'])
    assert.equal(comSenha[0]!.body.uploadId, (enviados()[0]!.body.attachments as string[])[0])
    assert.ok(!JSON.stringify(store.allEntries('byte')).includes(SENHA))
  } finally { store.retire() }
})

test('PDF com senha: enviar sem a senha segue o envio; o limite de tentativas aparece como limite', async () => {
  const { store, enviados, pdfSenha } = await abrir()
  try {
    store.send('', 'byte', { files: [arquivo('a.pdf')] })
    await settle()
    assert.equal(await pdfSenha.enviar('x'), 'errada')
    assert.equal(await pdfSenha.enviar('y'), 'errada')
    assert.equal(await pdfSenha.enviar('z'), 'limite')
    pdfSenha.pular()
    await settle()
    assert.equal(pdfSenha.atual, null)
    assert.equal(enviados().length, 1)
    store.send('sem pdf', 'byte', { files: [arquivo('nota.txt')] })
    await settle()
    assert.equal(pdfSenha.atual, null, 'arquivo sem senha não abre o diálogo')
  } finally { store.retire() }
})

test('PDF com senha: fechar ou enviar sem a senha espera a tentativa que está no Hub', async () => {
  let liberar = () => {}
  const { store, enviados, pdfSenha } = await abrir(new Promise<void>((resolve) => { liberar = resolve }))
  try {
    store.send('leia o extrato', 'byte', { files: [arquivo('extrato.pdf')] })
    await settle()
    const tentativa = pdfSenha.enviar(SENHA)
    await settle()
    assert.equal(pdfSenha.ocupado, true)
    assert.equal(pdfSenha.pular(), false, 'sem a senha só depois da resposta do Hub')
    assert.equal(await pdfSenha.enviar('outra'), 'falhou', 'uma tentativa por vez')
    await settle()
    assert.equal(enviados().length, 0, 'nada sai enquanto o Hub responde')
    assert.equal(pdfSenha.atual?.nome, 'extrato.pdf')
    liberar()
    assert.equal(await tentativa, 'aberto')
    await settle()
    assert.equal(pdfSenha.ocupado, false)
    assert.equal(pdfSenha.atual, null)
    assert.equal(enviados().length, 1)
  } finally { store.retire() }
})

test('PDF com senha: resposta perdida do unlockUpload não envia e mostra o erro', async () => {
  const { store, enviados, pdfSenha } = await abrir(Promise.resolve(), true)
  try {
    store.send('leia o extrato', 'byte', { files: [arquivo('extrato.pdf')] })
    await settle()
    assert.equal(await pdfSenha.enviar(SENHA), 'falhou')
    await settle()
    assert.equal(pdfSenha.atual, null, 'o diálogo fecha, sem oferecer o envio sem a senha')
    assert.equal(pdfSenha.pular(), false)
    assert.equal(enviados().length, 0, 'sem saber se o PDF abriu, nada é enviado')
    const local = store.allEntries('byte').find((e) => e.data.text === 'leia o extrato')
    assert.equal(local?.data.status, 'failed')
    assert.match(String(store.lastError), /Não deu para confirmar a senha com o Hub|Couldn't confirm the password/)
    assert.ok(!JSON.stringify(store.allEntries('byte')).includes(SENHA))
  } finally { store.retire() }
})
