import assert from 'node:assert/strict'
import { test } from 'node:test'
import { LoginAbortado, LoginEmAndamento } from './login-em-andamento.ts'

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

test('a conclusão que termina com o cancelamento por confirmar não limpa a tentativa; o próximo cancelar reenvia e só volta confirmado', async () => {
  const em = new LoginEmAndamento()
  const login = em.iniciar('notes', 'nonce-iiiiiiiiiiiiiiii')
  const primeira = porta()
  const enviadas: string[] = []
  const pedido = em.cancelar('notes', (n) => { enviadas.push(n); return primeira.promessa }, () => {})
  em.encerrar(login)
  assert.equal(em.atual, login, 'cancelando sem confirmação: o fim da conclusão não limpa')
  primeira.rejeitar(new Error('hub_fora'))
  await assert.rejects(pedido)
  em.encerrar(login)
  assert.equal(em.atual, login, 'cancelamento falhou: continua pendente depois de a conclusão sair de voo')
  const segunda = porta()
  let voltou = false
  const deNovo = em.cancelar('notes', (n) => { enviadas.push(n); return segunda.promessa }, () => {}).then(() => { voltou = true })
  await Promise.resolve()
  assert.equal(voltou, false, 'não devolve verdadeiro antes de o Hub confirmar')
  segunda.resolver()
  await deNovo
  assert.deepEqual(enviadas, ['nonce-iiiiiiiiiiiiiiii', 'nonce-iiiiiiiiiiiiiiii'])
  assert.equal(login.confirmada, true)
  assert.equal(em.atual, null)
})

test('sem cancelamento pendente, o fim da conclusão limpa a tentativa', () => {
  const em = new LoginEmAndamento()
  const login = em.iniciar('notes', 'nonce-jjjjjjjjjjjjjjjj')
  em.encerrar(login)
  assert.equal(em.atual, null)
})

test('uma tentativa nova não apaga a marca por confirmar da anterior: o próximo cancelar a reenvia', async () => {
  const em = new LoginEmAndamento()
  const velha = em.iniciar('notes', 'nonce-kkkkkkkkkkkkkkkk')
  await assert.rejects(em.cancelar('notes', async () => { throw new Error('hub_fora') }, () => {}))
  const nova = em.iniciar('notes', 'nonce-llllllllllllllll')
  const enviadas: string[] = []
  await em.cancelar('notes', async (n) => { enviadas.push(n) }, () => {})
  assert.deepEqual(enviadas.sort(), ['nonce-kkkkkkkkkkkkkkkk', 'nonce-llllllllllllllll'])
  assert.equal(velha.confirmada && nova.confirmada, true)
  assert.equal(em.atual, null)
})

test('cancelar enquanto o cliente é obtido aborta antes de qualquer chamada ao Hub', async () => {
  const em = new LoginEmAndamento()
  const login = em.iniciar('notes', 'nonce-mmmmmmmmmmmmmmmm')
  const cliente = porta()
  let chamouHub = false
  const rpc = em.comCliente(login, () => cliente.promessa.then(() => 'cliente'), () => { chamouHub = true })
  void em.cancelar('notes', async () => {}, () => {})
  cliente.resolver()
  await assert.rejects(rpc, LoginAbortado)
  assert.equal(chamouHub, false)
})

test('uma tentativa trocada enquanto o cliente é obtido também aborta', async () => {
  const em = new LoginEmAndamento()
  const velha = em.iniciar('notes', 'nonce-nnnnnnnnnnnnnnnn')
  const cliente = porta()
  const rpc = em.comCliente(velha, () => cliente.promessa.then(() => 'cliente'), () => 'rpc')
  em.iniciar('notes', 'nonce-oooooooooooooooo')
  cliente.resolver()
  await assert.rejects(rpc, LoginAbortado)
})

test('com a tentativa viva o cliente passa', async () => {
  const em = new LoginEmAndamento()
  const login = em.iniciar('notes', 'nonce-pppppppppppppppp')
  assert.equal(await em.comCliente(login, async () => 'cliente', (c) => c + ':rpc'), 'cliente:rpc')
})

test('nenhuma microtarefa entre a conferência e o despacho: um cancelar injetado depois do cliente não chega antes do RPC', async () => {
  const em = new LoginEmAndamento()
  const login = em.iniciar('notes', 'nonce-qqqqqqqqqqqqqqqq')
  let valiaNoDespacho: boolean | null = null
  const rpc = em.comCliente(login, async () => 'cliente', () => { valiaNoDespacho = em.vale(login); return 'rpc' })
  void Promise.resolve().then(() => Promise.resolve()).then(() => { login.cancelando = true })
  assert.equal(await rpc, 'rpc')
  assert.equal(valiaNoDespacho, true)
})

test('cancelar de outro conector ou sem tentativa não faz nada', async () => {
  const em = new LoginEmAndamento()
  await em.cancelar('notes', async () => { throw new Error('não devia enviar') }, () => {})
  const login = em.iniciar('notes', 'nonce-hhhhhhhhhhhhhhhh')
  await em.cancelar('outro', async () => { throw new Error('não devia enviar') }, () => {})
  assert.equal(em.vale(login), true)
})
