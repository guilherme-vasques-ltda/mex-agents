import assert from 'node:assert/strict'
import { test } from 'node:test'
import { capacidades } from '../../../../shared/fork-capacidades.ts'
import { createWebBridge } from '../../../../web/platform.ts'
import type { SpaceHello } from '../../../../shared/fork-space-hello.ts'
import { abasVisiveis, grupoDisponivel, mostraPerfilConta, visaoPorSpace, type ContextoGates, type ItemPorSpace } from './gates-capacidades.ts'
import { GRUPOS } from './mapa.ts'

const entrou = { isSignedIn: true, isExitUnresolved: false, isSigningOut: false }

test('Web: com a conta entrada, o bloco de perfil não renderiza (nem chama a ponte que devolve webUnavailable)', async () => {
  const bridge = createWebBridge()
  const cap = capacidades(bridge)
  assert.equal(mostraPerfilConta(cap, entrou), false)
  // Se o bloco renderizasse, esta seria a mensagem crua que o usuário veria.
  const r = await bridge.accountProfile.load()
  assert.equal(r.ok, false)
  assert.equal(!r.ok && r.message, 'webUnavailable')
})

test('Desktop: o bloco de perfil só aparece com a conta confirmada', () => {
  const cap = capacidades({ platform: 'darwin' })
  assert.equal(mostraPerfilConta(cap, entrou), true)
  assert.equal(mostraPerfilConta(cap, { ...entrou, isSignedIn: false }), false)
  assert.equal(mostraPerfilConta(cap, { ...entrou, isExitUnresolved: true }), false)
  assert.equal(mostraPerfilConta(cap, { ...entrou, isSigningOut: true }), false)
})

const gatesDe = (cap: ReturnType<typeof capacidades>, extra: Partial<ContextoGates> = {}): ContextoGates => ({ cap, open: false, hubs: 0, acessoAoComputador: false, contaEAssinatura: false, ...extra })
const ids = (abas: readonly { id: string }[] | undefined) => abas?.map((a) => a.id)
const abasDoGrupo = (id: string) => GRUPOS.find((g) => g.id === id)!.abas

test('Web: a aba Ícone do app (Aparência) só existe no Desktop', () => {
  assert.deepEqual(ids(abasVisiveis('appearance', abasDoGrupo('appearance'), gatesDe(capacidades(createWebBridge())))), ['tema', 'barra'])
  assert.deepEqual(ids(abasVisiveis('appearance', abasDoGrupo('appearance'), gatesDe(capacidades({ platform: 'win32' })))), ['tema', 'barra', 'icone'])
})

test('Contas de IA e uso: a aba Chaves some quando não há cofre do computador nem Hub', () => {
  const abas = abasDoGrupo('ai')
  assert.deepEqual(ids(abasVisiveis('ai', abas, gatesDe(capacidades(createWebBridge())))), ['contas', 'motores', 'uso'])
  assert.equal(abasVisiveis('ai', abas, gatesDe(capacidades(createWebBridge()), { hubs: 1 })), abas)
  assert.equal(abasVisiveis('ai', abas, gatesDe(capacidades({ platform: 'linux' }))), abas)
  // Outro grupo nunca perde aba por causa de Chaves.
  assert.equal(abasVisiveis('chat', abasDoGrupo('chat'), gatesDe(capacidades(createWebBridge()))), abasDoGrupo('chat'))
})

test('Computadores: a aba Acesso ao computador só com host local', () => {
  const abas = abasDoGrupo('computers')
  assert.deepEqual(ids(abasVisiveis('computers', abas, gatesDe(capacidades({ platform: 'darwin' })))), ['computadores'])
  assert.equal(abasVisiveis('computers', abas, gatesDe(capacidades({ platform: 'darwin' }), { acessoAoComputador: true })), abas)
})

test('Conta e assinatura: some só sem conta (sem cloudAccess não há o que mostrar); com cloudAccess fica acessível; os outros 8 sempre aparecem', () => {
  assert.equal(grupoDisponivel('account', { contaEAssinatura: false }), false)
  assert.equal(grupoDisponivel('account', { contaEAssinatura: true }), true)
  for (const g of GRUPOS.filter((x) => x.id !== 'account')) assert.equal(grupoDisponivel(g.id, { contaEAssinatura: false }), true, g.id)
})

// Gates por capacidade do Hub (README da reorganização, seção 4). Ausente vale zero (`capacidadeSpace`).
const hello = (extra: SpaceHello = {}): SpaceHello => extra

test('Pessoal sem o contrato: esconde o que soma vários Spaces (Uso, Armazenamento, "em uso por" das Contas)', () => {
  assert.equal(visaoPorSpace('uso', hello(), true), 'restrito', 'só os limites do plano')
  assert.equal(visaoPorSpace('armazenamento', hello(), true), 'restrito', 'só o total do computador')
  assert.equal(visaoPorSpace('contas', hello(), true), 'restrito', 'lista sem "em uso por"')
  assert.equal(visaoPorSpace('uso', null, true), 'restrito', 'sem hello vale zero')
})

test('Pessoal sem o contrato: Memória (Sobre você) e Delegação seguem como hoje (modo legado)', () => {
  for (const item of ['memoriaPerfil', 'delegacao'] as const) assert.equal(visaoPorSpace(item, hello(), true), 'completo', item)
})

test('fora do Pessoal, Uso, Armazenamento e Contas ficam como na main (inteiros), sem perder informação', () => {
  for (const item of ['uso', 'armazenamento', 'contas'] as const) {
    assert.equal(visaoPorSpace(item, hello(), false), 'completo', item)
    assert.equal(visaoPorSpace(item, null, false), 'completo', `${item} sem hello`)
  }
})

test('outro Space sem o contrato: Memória (Sobre você) e Delegação só mostram o aviso', () => {
  for (const item of ['memoriaPerfil', 'delegacao'] as const) assert.equal(visaoPorSpace(item, hello(), false), 'sem-capacidade', item)
})

test('com o contrato anunciado (número positivo), qualquer Space vê o item inteiro; zero, negativo ou não numérico não conta no Pessoal', () => {
  const todos: [ItemPorSpace, keyof SpaceHello][] = [['uso', 'spaceUsageContract'], ['armazenamento', 'spaceStorageContract'], ['contas', 'spaceEngineAccountsContract'], ['memoriaPerfil', 'spaceMemoryProfileContract'], ['delegacao', 'spaceDelegationContract'], ['historico', 'spaceBackgroundContract']]
  const somados: ItemPorSpace[] = ['uso', 'armazenamento', 'contas']
  for (const [item, chave] of todos) {
    for (const pessoal of [true, false]) assert.equal(visaoPorSpace(item, hello({ [chave]: 1 }), pessoal), 'completo', `${item} ${pessoal}`)
    // Sem contrato válido: os somados reduzem só no Pessoal; os do Space nunca ficam inteiros fora dele.
    const semContrato = (h: SpaceHello) => visaoPorSpace(item, h, somados.includes(item))
    for (const h of [hello({ [chave]: 0 }), hello({ [chave]: -1 }), hello({ [chave]: '1' as never })]) assert.notEqual(semContrato(h), 'completo', `${item} ${JSON.stringify(h)}`)
    // O contrato de outro item não abre este.
    assert.notEqual(semContrato(hello({ ...Object.fromEntries(todos.filter(([i]) => i !== item).map(([, c]) => [c, 1])) })), 'completo', `${item} só os outros`)
  }
})

test('Últimos trabalhos (histórico): sem o contrato nenhum Space o lê, nem o Pessoal; com o contrato, o Space ativo o vê', () => {
  for (const pessoal of [true, false]) {
    assert.equal(visaoPorSpace('historico', hello(), pessoal), 'sem-capacidade', `sem contrato ${pessoal}`)
    assert.equal(visaoPorSpace('historico', null, pessoal), 'sem-capacidade', `sem hello ${pessoal}`)
    assert.equal(visaoPorSpace('historico', hello({ spaceBackgroundContract: 1 }), pessoal), 'completo', `com contrato ${pessoal}`)
  }
})
