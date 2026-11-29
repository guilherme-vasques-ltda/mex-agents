import assert from 'node:assert/strict'
import test from 'node:test'
import { composioSimulado, substituicoesComposioSimulado } from '../../../demo/fake-composio.ts'
import { catalogo, conta, servico } from './dados-de-teste.ts'
import { separarAvancados } from './fork-catalogo-nuvem.ts'
import { agruparContas } from './regras.ts'

const google = servico('google-gerenciado', 'Google', { fonte: 'composio', tipos: [] })
const microsoft = servico('microsoft-gerenciado', 'Microsoft', { fonte: 'composio', tipos: [] })
const gmail = servico('gmail', 'Gmail', { fonte: 'mexerica' })
const outlook = servico('outlook', 'Outlook', { fonte: 'mexerica' })
const canva = servico('canva', 'Canva', { fonte: 'mexerica' })

test('opções próprias vão para Avançado sem duplicar e a lista de contas usa o catálogo inteiro', () => {
  const inteiro = [google, gmail, microsoft, outlook, canva]
  const { lista, avancados } = separarAvancados(inteiro, substituicoesComposioSimulado, () => true)
  assert.deepEqual(lista, [google, microsoft, canva])
  assert.deepEqual(avancados, [gmail, outlook])
  const contas = [conta('a', 'Google local', gmail.id), conta('b', 'Microsoft local', outlook.id)]
  assert.deepEqual(agruparContas(contas, catalogo(inteiro)), [
    { servico: gmail.id, marca: gmail.marca, nome: 'Gmail', contas: [contas[0]] },
    { servico: outlook.id, marca: outlook.marca, nome: 'Outlook', contas: [contas[1]] },
  ])
})

test('fonte vencida, desligada, sem projeção ou sem acesso não oculta a opção própria', () => {
  for (const entrada of [
    { ficha: { ...google, conferenciaVigente: false, diasDesdeConferencia: 91 }, disponivel: true },
    { ficha: { ...google, conectavel: false }, disponivel: true },
    { ficha: { ...google, emBreve: 'Em breve' }, disponivel: true },
    { ficha: { ...google, fonte: 'mexerica' as const }, disponivel: true },
    { ficha: google, disponivel: false },
  ]) {
    const fichas = [entrada.ficha, gmail, canva]
    assert.deepEqual(separarAvancados(fichas, substituicoesComposioSimulado, () => entrada.disponivel), { lista: fichas, avancados: [] })
  }
  assert.deepEqual(separarAvancados([google, gmail], [], () => true), { lista: [google, gmail], avancados: [] })
})

test('o Worker desligado mantém o próprio na lista principal', () => {
  const indisponivel = composioSimulado('desligada')
  const fichas = [google, gmail, canva]
  const { lista, avancados } = separarAvancados(fichas, substituicoesComposioSimulado, () => indisponivel.estado.tipo !== 'indisponivel')
  assert.deepEqual(lista, fichas)
  assert.deepEqual(avancados, [])
})
