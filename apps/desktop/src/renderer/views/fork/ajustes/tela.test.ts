// D70 (ajustes-tela-01): só o roteamento da tela de Ajustes.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { TelaAjustes, nomeDoSpaceAtivo, voltarDosAjustes } from './tela.ts'

const tick = () => new Promise<void>((r) => queueMicrotask(r))

test('abre em Geral sem página, ou no grupo do id antigo pedido', () => {
  const tela = new TelaAjustes()
  assert.equal(tela.open, false)
  tela.show()
  assert.equal(tela.grupo, 'general')
  assert.equal(tela.lista, true, 'sem pedido: no celular, a lista')
  tela.show('storage')
  assert.equal(tela.grupo, 'advanced')
  assert.equal(tela.aba, 'computador')
  assert.equal(tela.lista, false, 'com pedido: direto na página')
  // MX-145 E2: Uso abre em Por conta; o sub-seletor guarda a escolha.
  tela.show('usage')
  assert.equal(tela.grupo, 'ai')
  assert.equal(tela.aba, 'uso')
  assert.equal(tela.sub, 'conta')
  tela.setSub('modelo')
  assert.equal(tela.sub, 'modelo')
  tela.show('usage', 'bot')
  assert.equal(tela.sub, 'bot')
})

test('a aba antiga leva à aba nova; aba desconhecida cai na primeira; a última aba volta ao reabrir o grupo', () => {
  const tela = new TelaAjustes()
  tela.show('ai-accounts', 'motores')
  assert.equal(tela.aba, 'motores')
  tela.close()
  tela.show('ai')
  assert.equal(tela.aba, 'motores', 'um grupo novo sem aba reabre a última da sessão')
  tela.setAba('nao-existe')
  assert.equal(tela.aba, 'motores')
  tela.show('ai-accounts', 'nao-existe')
  assert.equal(tela.aba, 'contas', 'aba pedida e desconhecida cai na primeira, mesmo com outra lembrada')
  const nova = new TelaAjustes()
  nova.show('ai-accounts', 'nao-existe')
  assert.equal(nova.aba, 'contas')
  nova.setAba('motores')
  nova.setGrupo('general')
  assert.equal(nova.aba, null, 'Geral não tem abas')
  nova.setGrupo('ai')
  assert.equal(nova.aba, 'motores')
})

test('Voz se divide: Voz para texto e Ao vivo em Conversas e voz; Chaves em Contas de IA e uso', () => {
  const tela = new TelaAjustes()
  tela.show('voice')
  assert.deepEqual([tela.grupo, tela.aba], ['chat', 'ouvir'])
  tela.show('voice', 'vivo')
  assert.deepEqual([tela.grupo, tela.aba], ['chat', 'vivo'])
  tela.show('voice', 'chaves')
  assert.deepEqual([tela.grupo, tela.aba], ['ai', 'chaves'])
})

test('celular: Voltar da página vai à lista; da lista, fecha; escolher um grupo abre a página', () => {
  const tela = new TelaAjustes()
  tela.show('memory')
  voltarDosAjustes(tela, true)
  assert.equal(tela.open, true)
  assert.equal(tela.lista, true)
  tela.setGrupo('help')
  assert.deepEqual([tela.grupo, tela.lista], ['help', false])
  voltarDosAjustes(tela, true)
  voltarDosAjustes(tela, true)
  assert.equal(tela.open, false)
  // Largo: Voltar fecha de uma vez.
  tela.show('memory')
  voltarDosAjustes(tela, false)
  assert.equal(tela.open, false)
})

test('fechar fecha uma vez; fechada, trocar de página não abre', async () => {
  const tela = new TelaAjustes()
  let avisos = 0
  tela.subscribe(() => avisos++)
  tela.setGrupo('chat')
  assert.equal(tela.open, false)
  tela.show('usage')
  await tick()
  tela.close()
  await tick()
  assert.equal(avisos, 2)
  tela.close()
  await tick()
  assert.equal(avisos, 2, 'fechar o que já está fechado não avisa')
})

test('Voltar e Esc devolvem o foco; ir a outro lugar não', () => {
  const tela = new TelaAjustes()
  let foco = 0
  tela.aoFechar = () => foco++
  tela.show()
  voltarDosAjustes(tela)
  assert.equal(tela.open, false)
  assert.equal(foco, 1)
  tela.show()
  tela.close(false)
  assert.equal(foco, 1)
})

test('abrir Ajustes fecha o lugar aberto antes (Rotinas)', () => {
  const tela = new TelaAjustes()
  let rotinas = true
  tela.aoAbrir = () => { rotinas = false }
  tela.show('voice')
  assert.equal(rotinas, false)
  assert.equal(tela.grupo, 'chat')
})

test('cabeçalho da lateral: o nome do Space ativo; Pessoal só sem Space ativo', () => {
  assert.equal(nomeDoSpaceAtivo(null, [{ id: 's1', name: 'Empresa' }]), null)
  assert.equal(nomeDoSpaceAtivo({ spaceId: 's1', record: { name: 'Empresa' } }, undefined), 'Empresa')
  assert.equal(nomeDoSpaceAtivo({ spaceId: 's1', record: null }, [{ id: 's0', name: 'Outro' }, { id: 's1', name: 'Loja' }]), 'Loja', 'sem o registro ainda, pela lista do computador')
  assert.equal(nomeDoSpaceAtivo({ spaceId: 's9', record: null }, [{ id: 's1', name: 'Loja' }]), null, 'nunca o nome de outro Space')
})
