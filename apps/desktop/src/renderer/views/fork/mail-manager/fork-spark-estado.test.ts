import assert from 'node:assert/strict'
import test from 'node:test'
import { EstadoSparkCli } from './fork-spark-estado.ts'

test('Spark CLI ausente, com erro ou com consulta cancelada não aparece', async () => {
  const controller = new AbortController()
  const absent = new EstadoSparkCli(() => undefined)
  await absent.ler(controller.signal)
  assert.equal(absent.version, null)
  let opens = 0
  const failure = new EstadoSparkCli(() => ({
    version: async () => { throw new Error('Falhou') },
    openDesktop: async () => { opens++; return true },
  }))
  await failure.ler(controller.signal)
  await failure.abrir()
  assert.equal(failure.version, null)
  assert.equal(opens, 0)
  const found = new EstadoSparkCli(() => ({ version: async () => '1.4.3', openDesktop: async () => true }))
  const read = found.ler(controller.signal)
  controller.abort()
  await read
  assert.equal(found.version, null)
})

test('Spark CLI só abre uma vez por vez e pode tentar de novo depois de falhar', async () => {
  let calls = 0
  let resolve!: (ok: boolean) => void
  const response = new Promise<boolean>((done) => { resolve = done })
  const model = new EstadoSparkCli(() => ({
    version: async () => '1.4.3',
    openDesktop: () => ++calls === 1 ? response : Promise.resolve(true),
  }))
  await model.ler(new AbortController().signal)
  assert.equal(model.version, '1.4.3')
  const opening = model.abrir()
  assert.equal(model.opening, true)
  await model.abrir()
  assert.equal(calls, 1)
  resolve(false)
  await opening
  assert.equal(model.failed, true)
  assert.equal(model.opening, false)
  await model.abrir()
  assert.equal(calls, 2)
  assert.equal(model.failed, false)
})
