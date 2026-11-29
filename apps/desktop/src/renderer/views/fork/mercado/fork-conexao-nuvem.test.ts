import assert from 'node:assert/strict'
import test from 'node:test'
import { composioSimulado } from '../../../demo/fake-composio.ts'

test('conta ativa sem e-mail usa nome neutro e não pressupõe permissões verificadas', async () => {
  const conexao = composioSimulado('ativa')
  assert.deepEqual(conexao.estado, { tipo: 'pronto' })
  const inicio = await conexao.iniciar()
  assert.equal(inicio.tipo, 'pendente')
  const estado = await conexao.consultar(inicio.tentativa)
  assert.deepEqual(estado, { tipo: 'ativo', conta: {
    nome: 'Google 1',
    permissoesFaltantes: null,
    quemUsa: [{ id: 'bot-exemplo', nome: 'Berga' }],
  } })
})

test('o retorno não prova conexão e outra tentativa não pode virar conta ativa', async () => {
  const conexao = composioSimulado('pendente')
  assert.deepEqual(await conexao.consultar('active'), { tipo: 'indisponivel' })
  const anterior = await conexao.iniciar()
  const atual = await conexao.iniciar()
  assert.equal(anterior.tipo, 'pendente')
  assert.equal(atual.tipo, 'pendente')
  assert.deepEqual(await conexao.consultar(anterior.tentativa), { tipo: 'indisponivel' })
  assert.deepEqual(await conexao.consultar(atual.tentativa), atual)
})

test('sem sessão, acesso ou serviço ligado, não há tentativa nem conta', async () => {
  for (const situacao of ['semSessao', 'semAcesso', 'desligada'] as const) {
    const conexao = composioSimulado(situacao)
    assert.deepEqual(conexao.estado, { tipo: 'indisponivel' })
    assert.deepEqual(await conexao.iniciar(), { tipo: 'indisponivel' })
    assert.deepEqual(await conexao.consultar('tentativa-1'), { tipo: 'indisponivel' })
  }
})

test('expiração só abre nova tentativa com nova intenção', async () => {
  const expirada = composioSimulado('expirada')
  assert.deepEqual(expirada.estado, { tipo: 'expirado' })
  assert.deepEqual(await expirada.consultar('tentativa-1'), { tipo: 'indisponivel' })
  assert.equal((await expirada.iniciar()).tipo, 'pendente')
})
