import { test } from 'node:test'
import assert from 'node:assert/strict'
import { chaveDoArquivo, lerPedido, mostravel, pastaDeAprovacoes, resposta } from './fork-executor-aprovacao.ts'

const valido = {
  versao: 1, chave: '0123456789abcdef', codigo: 'AC34', programa: 'ferramenta', caminho: '/opt/ferramenta/bin/ferramenta',
  argumentos: ['--x', '; rm -rf ~'], pasta: '/home/usuario', tempoMaximoS: 30, bot: 'Berga', motivo: 'pedido do dono', expiraEm: 2_000,
}

test('a pasta de aprovações é a mesma pasta de dados que o executor usa em cada sistema', () => {
  assert.equal(pastaDeAprovacoes('darwin', {}, '/Users/usuario'), '/Users/usuario/Library/Application Support/Mexerica/executor/aprovacoes')
  assert.equal(pastaDeAprovacoes('linux', {}, '/home/usuario'), '/home/usuario/.local/share/Mexerica/executor/aprovacoes')
  assert.equal(pastaDeAprovacoes('linux', { XDG_DATA_HOME: '/dados' }, '/home/usuario'), '/dados/Mexerica/executor/aprovacoes')
  assert.equal(pastaDeAprovacoes('linux', { XDG_DATA_HOME: 'relativa' }, '/home/usuario'), '/home/usuario/.local/share/Mexerica/executor/aprovacoes')
  assert.equal(pastaDeAprovacoes('win32', { APPDATA: 'C:\\Users\\usuario\\AppData\\Roaming' }, 'C:\\Users\\usuario'), 'C:\\Users\\usuario\\AppData\\Roaming\\Mexerica\\executor\\aprovacoes')
  assert.equal(pastaDeAprovacoes('win32', {}, 'C:\\Users\\usuario'), null)
})

test('só pedidos completos e no prazo viram cartão', () => {
  assert.deepEqual(lerPedido(JSON.stringify(valido), 1_000)?.argumentos, ['--x', '; rm -rf ~'])
  assert.equal(lerPedido(JSON.stringify(valido), 2_000), null, 'vencido')
  for (const ruim of [{ versao: 2 }, { chave: '../x' }, { codigo: '' }, { argumentos: 'a b' }, { argumentos: [1] }, { caminho: '' }, { expiraEm: '9' }]) {
    assert.equal(lerPedido(JSON.stringify({ ...valido, ...ruim }), 1_000), null, JSON.stringify(ruim))
  }
  assert.equal(lerPedido('não é json', 1_000), null)
  assert.equal(lerPedido('[]', 1_000), null)
  assert.equal(lerPedido(JSON.stringify({ ...valido, bot: 7 }), 1_000)?.bot, null)
})

test('só o arquivo de pedido com chave hexadecimal é lido', () => {
  assert.equal(chaveDoArquivo('0123456789abcdef.pedido.json'), '0123456789abcdef')
  for (const nome of ['app.json', '0123456789abcdef.resposta.json', '0123456789abcdef.pedido.tmp-1', '../0123456789abcdef.pedido.json']) {
    assert.equal(chaveDoArquivo(nome), null, nome)
  }
})

test('controle e marcas de direção aparecem escapados no cartão', () => {
  assert.equal(mostravel('a\nb\u202ec'), 'a\\u{a}b\\u{202e}c')
  assert.equal(mostravel('; rm -rf ~'), '; rm -rf ~')
  assert.equal(mostravel('a\u2060b\ufeff'), 'a\\u{2060}b\\u{feff}')
})

test('a resposta repete chave e código do pedido e só "permitir" libera', () => {
  const pedido = lerPedido(JSON.stringify(valido), 1_000)!
  assert.deepEqual(JSON.parse(resposta(pedido, true)), { chave: '0123456789abcdef', codigo: 'AC34', decisao: 'permitir' })
  assert.equal(JSON.parse(resposta(pedido, false)).decisao, 'negar')
})
