import assert from 'node:assert/strict'
import { test } from 'node:test'
import { LoginEmAndamento } from './login-em-andamento.ts'

function porta() {
  let resolver!: () => void
  let rejeitar!: (e: Error) => void
  const promessa = new Promise<void>((ok, nao) => { resolver = ok; rejeitar = nao })
  return { promessa, resolver, rejeitar }
}

test('dois cancelar ao mesmo tempo com a entrega falhando: ambos falham e só uma marca é enviada', async () => {
  const em = new LoginEmAndamento()
  const login = em.iniciar('notes', 'nonce-aaaaaaaaaaaaaaaa')
  login.tentativa = 7
  const entrega = porta()
  const enviadas: string[] = []
  const fechados: number[] = []
  const entregar = (n: string) => { enviadas.push(n); return entrega.promessa }
  const resultados: string[] = []
  const a = em.cancelar('notes', entregar, (t) => fechados.push(t)).then(() => resultados.push('a:ok'), () => resultados.push('a:falhou'))
  const b = em.cancelar('notes', entregar, (t) => fechados.push(t)).then(() => resultados.push('b:ok'), () => resultados.push('b:falhou'))
  await Promise.resolve()
  assert.deepEqual(resultados, [], 'nenhum volta antes de a entrega acabar')
  entrega.rejeitar(new Error('hub_fora'))
  await Promise.all([a, b])
  assert.deepEqual(resultados.sort(), ['a:falhou', 'b:falhou'])
  assert.deepEqual(enviadas, ['nonce-aaaaaaaaaaaaaaaa'])
  assert.deepEqual(fechados, [7])
  assert.equal(em.atual, login, 'sem confirmação a tentativa continua registrada, cancelada')
  assert.equal(em.vale(login), false)
})

test('depois da falha um novo cancelar reenvia a marca e, confirmada, encerra a tentativa', async () => {
  const em = new LoginEmAndamento()
  em.iniciar('notes', 'nonce-bbbbbbbbbbbbbbbb')
  let tentativas = 0
  const entregar = async () => { tentativas++; if (tentativas === 1) throw new Error('hub_fora') }
  await assert.rejects(em.cancelar('notes', entregar, () => {}))
  await em.cancelar('notes', entregar, () => {})
  assert.equal(tentativas, 2)
  assert.equal(em.atual, null)
})

test('dois cancelar ao mesmo tempo com a entrega confirmada: ambos voltam depois da confirmação', async () => {
  const em = new LoginEmAndamento()
  em.iniciar('notes', 'nonce-cccccccccccccccc')
  const entrega = porta()
  let enviadas = 0
  const entregar = () => { enviadas++; return entrega.promessa }
  const voltou: string[] = []
  const a = em.cancelar('notes', entregar, () => {}).then(() => voltou.push('a'))
  const b = em.cancelar('notes', entregar, () => {}).then(() => voltou.push('b'))
  await Promise.resolve()
  assert.deepEqual(voltou, [])
  entrega.resolver()
  await Promise.all([a, b])
  assert.deepEqual(voltou.sort(), ['a', 'b'])
  assert.equal(enviadas, 1)
  assert.equal(em.atual, null)
})

test('cancelamento antigo que falha depois de uma tentativa nova não mexe na nova', async () => {
  const em = new LoginEmAndamento()
  const velha = em.iniciar('notes', 'nonce-dddddddddddddddd')
  const entrega = porta()
  const pedido = em.cancelar('notes', () => entrega.promessa, () => {})
  const nova = em.iniciar('notes', 'nonce-eeeeeeeeeeeeeeee')
  entrega.rejeitar(new Error('hub_fora'))
  await assert.rejects(pedido)
  assert.equal(em.atual, nova)
  assert.equal(em.vale(nova), true)
  assert.equal(velha.cancelando, true)
})

test('cancelamento antigo que dá certo depois de uma tentativa nova não a encerra', async () => {
  const em = new LoginEmAndamento()
  em.iniciar('notes', 'nonce-ffffffffffffffff')
  const entrega = porta()
  const pedido = em.cancelar('notes', () => entrega.promessa, () => {})
  const nova = em.iniciar('notes', 'nonce-gggggggggggggggg')
  entrega.resolver()
  await pedido
  assert.equal(em.atual, nova)
  assert.equal(em.vale(nova), true)
})

test('cancelar de outro conector ou sem tentativa não faz nada', async () => {
  const em = new LoginEmAndamento()
  await em.cancelar('notes', async () => { throw new Error('não devia enviar') }, () => {})
  const login = em.iniciar('notes', 'nonce-hhhhhhhhhhhhhhhh')
  await em.cancelar('outro', async () => { throw new Error('não devia enviar') }, () => {})
  assert.equal(em.vale(login), true)
})
