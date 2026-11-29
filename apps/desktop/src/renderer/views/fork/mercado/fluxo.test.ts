import assert from 'node:assert/strict'
import { test } from 'node:test'
import { FluxoConectar, valorDoCabecalho, type Dependencias } from './fluxo.ts'
import { conta, grupo, servico, tipo } from './dados-de-teste.ts'

type Chamada = { metodo: string; corpo: Record<string, unknown> }

/** Um Hub de mentira: guarda cada chamada e responde pela função dada; nada de rede. */
function montar(responder: (c: Chamada) => unknown, extra: Partial<Dependencias> = {}) {
  const chamadas: Chamada[] = []
  const cliente = { call: async (metodo: string, corpo: Record<string, unknown>) => { const c = { metodo, corpo }; chamadas.push(c); return responder(c) } }
  const eventos: string[] = []
  const deps: Dependencias = {
    cliente: async () => cliente as never,
    entrar: async (id) => { eventos.push(`entrar:${id}`); return true },
    abrirNoNavegador: (url) => { eventos.push(`abrir:${url}`) },
    cancelarLogin: async (id) => { eventos.push(`cancelarLogin:${id}`) },
    verificar: async (id) => { eventos.push(`verificar:${id}`); return { status: 'ready' } },
    guardarChave: async (id, campos) => { eventos.push(`chave:${id}:${Object.keys(campos)[0]}`) },
    reler: async () => { eventos.push('reler') },
    ...extra,
  }
  return { chamadas, eventos, deps }
}

const ficha = (contas: { id: string; name: string; identidade: null }[]) =>
  servico('stripe', 'Stripe', { contas, tipos: [tipo([grupo('ler', { padrao: true }), grupo('faturas')])] })

test('Microsoft confirma o código sem iniciar o conector durante a configuração', async () => {
  const s = servico('outlook', 'Outlook', { tipos: [tipo([grupo('ler', { padrao: true })], { tipo: 'local', id: 'outlook.local' })] })
  let autorizar!: (status: { status: 'authorized' }) => void
  const status = new Promise<{ status: 'authorized' }>((resolve) => { autorizar = resolve })
  let avisarConsulta!: () => void
  const pediuStatus = new Promise<void>((resolve) => { avisarConsulta = resolve })
  const { chamadas, eventos, deps } = montar(({ metodo, corpo }) => {
    if (metodo === 'marketConectar') return { connector: conta('a', 'Outlook', s.id), proximoPasso: 'entrar' }
    assert.equal(metodo, 'marketMicrosoftLogin')
    if (corpo.action === 'start') return { callback: 'device_code', url: 'https://microsoft.com/devicelogin', deviceCode: 'TEST-0000', deviceTicket: 'fixture' }
    avisarConsulta()
    return status
  })
  const f = new FluxoConectar(s, s.tipos[0], deps)
  f.abrirLoginDispositivo()
  assert.deepEqual(eventos, [])
  await f.confirmar()
  assert.equal(chamadas.length, 0)
  f.aceitarExecucaoLocal(true)
  const concluido = f.confirmar()
  await pediuStatus
  assert.equal(chamadas[0].corpo.aceitaExecucaoLocal, true)
  assert.deepEqual(chamadas[2].corpo, { action: 'status', ticket: 'fixture' })
  assert.equal(f.codigoDispositivo?.codigo, 'TEST-0000')
  assert.deepEqual(eventos, ['reler'])
  f.abrirLoginDispositivo()
  assert.deepEqual(eventos, ['reler', 'abrir:https://microsoft.com/devicelogin'])
  autorizar({ status: 'authorized' })
  await concluido
  assert.equal(f.codigoDispositivo, null)
  assert.equal(f.passo, 'pronto')
  f.abrirLoginDispositivo()
  assert.deepEqual(eventos, ['reler', 'abrir:https://microsoft.com/devicelogin', 'reler'])
})

test('Microsoft cancela o desafio anterior antes de tentar novamente após falha na consulta', async () => {
  const s = servico('outlook', 'Outlook', { tipos: [tipo([grupo('ler', { padrao: true })], { tipo: 'local', id: 'outlook.local' })] })
  let inicio = 0
  const { chamadas, deps } = montar(({ metodo, corpo }) => {
    assert.equal(metodo, 'marketMicrosoftLogin')
    if (corpo.action === 'start') {
      inicio++
      return { callback: 'device_code', url: 'https://microsoft.com/devicelogin', deviceCode: 'TEST-0000', deviceTicket: `fixture-${inicio}` }
    }
    if (corpo.action === 'cancel') return { status: 'cancelled' }
    if (inicio === 1) throw new Error('consulta indisponível')
    return { status: 'authorized' }
  })
  const f = new FluxoConectar(s, s.tipos[0], deps)
  await f.reentrar(conta('a', 'Outlook', s.id))
  assert.notEqual(f.falhaDeEntrada, null)
  assert.equal(f.codigoDispositivo, null)
  await f.entrar()
  assert.deepEqual(chamadas.map(({ corpo }) => [corpo.action, corpo.ticket]), [
    ['start', undefined], ['status', 'fixture-1'], ['cancel', 'fixture-1'], ['start', undefined], ['status', 'fixture-2'],
  ])
  assert.equal(f.passo, 'pronto')
})

test('Microsoft mantém o ticket se cancelar falhar e preserva a conta existente', async () => {
  const s = servico('outlook', 'Outlook', { tipos: [tipo([grupo('ler', { padrao: true })], { tipo: 'local', id: 'outlook.local' })] })
  let avisarConsulta!: () => void
  const pediuStatus = new Promise<void>((resolve) => { avisarConsulta = resolve })
  let autorizar!: (status: { status: 'authorized' }) => void
  const status = new Promise<{ status: 'authorized' }>((resolve) => { autorizar = resolve })
  let podeCancelar = false
  const { chamadas, deps, eventos } = montar(({ metodo, corpo }) => {
    assert.equal(metodo, 'marketMicrosoftLogin')
    if (corpo.action === 'start') return { callback: 'device_code', url: 'https://microsoft.com/devicelogin', deviceCode: 'TEST-0000', deviceTicket: 'fixture' }
    if (corpo.action === 'cancel') {
      if (!podeCancelar) throw new Error('consulta indisponível')
      return { status: 'cancelled' }
    }
    avisarConsulta()
    return status
  })
  const f = new FluxoConectar(s, s.tipos[0], deps)
  const entrou = f.reentrar(conta('a', 'Outlook', s.id))
  await pediuStatus
  assert.equal(await f.cancelar(), false)
  assert.equal(f.codigoDispositivo, null)
  assert.equal(f.conta?.id, 'a')
  podeCancelar = true
  assert.equal(await f.cancelar(), true)
  autorizar({ status: 'authorized' })
  await entrou
  assert.notEqual(f.passo, 'pronto')
  assert.equal(f.conta, null)
  assert.deepEqual(chamadas.filter(({ corpo }) => corpo.action === 'cancel').map(({ corpo }) => corpo.ticket), ['fixture', 'fixture'])
  assert.deepEqual(eventos, ['reler'])
})

test('app próprio usa o cofre da ficha e não manda a chave no pedido de conexão', async () => {
  const s = ficha([])
  const jeito = { ...s.tipos[0], auth: {
    modo: 'app_proprio' as const, provedor: s.id, emissor: 'https://auth.example.invalid', guia: [],
    configuracao: { cadastro: 'https://auth.example.invalid/config' },
  } }
  const { chamadas, deps } = montar(({ metodo }) => {
    if (metodo === 'marketAppProprioSalvar') return { configurado: true }
    if (metodo === 'marketAppProprioRemover') return { configurado: false }
    return { connector: conta('a', 'Fixture', s.id), proximoPasso: 'entrar' }
  })
  const f = new FluxoConectar(s, jeito, deps, { app: { configurado: false }, spaceId: 'fixture-space', redirects: [] })
  await f.confirmar()
  assert.equal(chamadas.length, 0)
  assert.equal(await f.escreverAppProprio({ id: 'fixture-id', chave: 'fixture-only' }), true)
  assert.equal(f.podeContinuar, true)
  assert.equal(await f.escreverAppProprio(), true)
  assert.equal(f.podeContinuar, false)
  await f.escreverAppProprio({ id: 'fixture-id', chave: 'fixture-only' })
  await f.confirmar()
  const alvo = { servico: 'stripe', tipo: jeito.id, spaceId: 'fixture-space' }
  assert.deepEqual(chamadas[0], { metodo: 'marketAppProprioSalvar', corpo: { ...alvo, clientId: 'fixture-id', clientSecret: 'fixture-only' } })
  assert.deepEqual(chamadas[1], { metodo: 'marketAppProprioRemover', corpo: alvo })
  assert.deepEqual(chamadas[3], { metodo: 'marketConectar', corpo: { ...alvo, liberacoes: ['ler'] } })
  assert.equal(f.passo, 'pronto')
})

test('app próprio relê o Space após resposta perdida e não presume que a chave ficou salva', async () => {
  const s = ficha([])
  const jeito = { ...s.tipos[0], auth: {
    modo: 'app_proprio' as const, provedor: s.id, emissor: 'https://auth.example.invalid', guia: [],
    configuracao: { cadastro: 'https://auth.example.invalid/config' },
  } }
  let configurar = false
  let spaceId = 'fixture-space'
  const { deps } = montar(({ metodo }) => {
    if (metodo === 'marketCatalogo') return { spaceId, appsProprios: { [jeito.id]: { configurado: configurar } } }
    throw new Error('resposta perdida')
  })
  const f = new FluxoConectar(s, jeito, deps, { app: { configurado: true }, spaceId, redirects: [] })
  assert.equal(await f.escreverAppProprio(), false)
  assert.equal(f.podeContinuar, false)
  configurar = true
  assert.equal(await f.escreverAppProprio({ id: 'fixture-id', chave: 'fixture-only' }), false)
  assert.equal(f.podeContinuar, true)
  spaceId = 'outro-space'
  assert.equal(await f.escreverAppProprio(), false)
  assert.equal(f.podeContinuar, false)
})

test('1ª conta: não pede nome, manda o padrão seguro e segue do login à conferência até ficar pronta', async () => {
  const s = ficha([])
  const { chamadas, eventos, deps } = montar(() => ({ connector: conta('stripe-1', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'entrar' }))
  const f = new FluxoConectar(s, s.tipos[0], deps)
  assert.equal(f.podeContinuar, true)
  await f.confirmar()
  assert.equal(chamadas.length, 1)
  assert.deepEqual(chamadas[0].corpo, { servico: 'stripe', tipo: 'x.oficial_oauth', liberacoes: ['ler'] })
  assert.deepEqual(eventos, ['reler', 'entrar:stripe-1', 'verificar:stripe-1', 'reler'])
  assert.equal(f.passo, 'pronto')
  assert.equal(f.conta?.id, 'stripe-1')
})

test('2ª conta: o campo do nome novo já vem com "Stripe 2" e o nome sugerido é o que vai ao Hub se a pessoa não mexer', async () => {
  const s = ficha([{ id: 'a', name: 'Stripe – Loja', identidade: null }])
  const { chamadas, deps } = montar(() => ({ connector: conta('stripe-2', 'Stripe 2', 'stripe'), proximoPasso: 'entrar' }))
  const f = new FluxoConectar(s, s.tipos[0], deps)
  assert.equal(f.nomeDaNova, 'Stripe 2')
  assert.equal(f.podeContinuar, true)
  await f.confirmar()
  assert.equal(chamadas[0].corpo.nome, 'Stripe 2')
  const editavel = new FluxoConectar(s, s.tipos[0], deps)
  editavel.nomear('nova', 'Stripe – Consultoria')
  assert.equal(editavel.nomeDaNova, 'Stripe – Consultoria')
})

test('perfil com filtro só pede confirmação de acesso de escrita quando selecionado', async () => {
  const s = servico('fixture-filtro', 'Serviço fictício', {
    tipos: [tipo([grupo('ler', { padrao: true, imposicao: 'escopo' }), grupo('acoes', { imposicao: 'filtro' })])],
  })
  const { chamadas, deps } = montar(() => ({ connector: conta('a', 'Serviço fictício', s.id), proximoPasso: 'chave' }))
  const f = new FluxoConectar(s, s.tipos[0], deps)
  assert.equal(f.credencialComEscrita, false)
  f.alternar('acoes')
  assert.equal(f.credencialComEscrita, true)
  f.voltarAoPadrao()
  assert.equal(f.credencialComEscrita, false)
  f.alternar('acoes')
  await f.confirmar()
  assert.equal(chamadas[0].corpo.aceitaCredencialComEscrita, true)
})

test('2ª conta: sem os dois nomes não continua; com eles, manda nome e nomePrimeira', async () => {
  const s = ficha([{ id: 'a', name: 'Stripe', identidade: null }])
  const { chamadas, deps } = montar(() => ({ connector: conta('stripe-2', 'Stripe – Consultoria', 'stripe'), proximoPasso: 'entrar' }))
  const f = new FluxoConectar(s, s.tipos[0], deps)
  assert.equal(f.podeContinuar, false)
  f.nomear('nova', 'Stripe – Consultoria')
  assert.equal(f.podeContinuar, false)
  f.nomear('primeira', 'Stripe – Loja')
  assert.equal(f.podeContinuar, true)
  await f.confirmar()
  assert.deepEqual(chamadas[0].corpo, { servico: 'stripe', tipo: 'x.oficial_oauth', liberacoes: ['ler'], nome: 'Stripe – Consultoria', nomePrimeira: 'Stripe – Loja' })
})

test('nome repetido: a recusa do Hub cai no campo do nome novo e nada avança', async () => {
  const s = ficha([{ id: 'a', name: 'Stripe – Loja', identidade: null }])
  const { eventos, deps } = montar(() => { throw new Error('nome_repetido: já existe "Stripe – Loja" neste Space') })
  const f = new FluxoConectar(s, s.tipos[0], deps)
  f.nomear('nova', 'Stripe – Loja')
  await f.confirmar()
  assert.equal(f.passo, 'configurar')
  assert.equal(f.erro?.codigo, 'nome_repetido')
  assert.equal(f.erro?.campo, 'nova')
  assert.deepEqual(eventos, [])
  f.nomear('nova', 'Stripe – Loja 2')
  assert.equal(f.erro, null)
})

test('sem nenhuma liberação marcada não continua; "voltar ao padrão seguro" devolve o padrão', async () => {
  const s = ficha([])
  const { deps } = montar(() => ({}))
  const f = new FluxoConectar(s, s.tipos[0], deps)
  f.alternar('ler')
  assert.equal(f.podeContinuar, false)
  f.voltarAoPadrao()
  assert.deepEqual(f.escolhidos, ['ler'])
  assert.equal(f.podeContinuar, true)
})

test('login que falha volta ao passo de entrar com o motivo, e Tentar de novo refaz; cancelar apaga a conta pela metade', async () => {
  const s = ficha([])
  let tentativas = 0
  const { chamadas, eventos, deps } = montar(
    (c) => (c.metodo === 'marketConectar' ? { connector: conta('stripe-1', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'entrar' } : { removed: true, bots: [], revogadoNoFornecedor: false }),
    { entrar: async () => { tentativas++; if (tentativas === 1) throw new Error('login recusado'); return true } },
  )
  const f = new FluxoConectar(s, s.tipos[0], deps)
  await f.confirmar()
  assert.equal(f.passo, 'entrando')
  assert.equal(f.falhaDeEntrada, 'login recusado')
  await f.entrar()
  assert.equal(f.passo, 'pronto')
  // Cancelar depois de pronto não apaga nada.
  await f.cancelar()
  assert.equal(chamadas.some((c) => c.metodo === 'marketContaDesconectar'), false)
  assert.ok(eventos.includes('verificar:stripe-1'))

  const g = montar(
    (c) => (c.metodo === 'marketConectar' ? { connector: conta('stripe-9', 'Stripe', 'stripe'), proximoPasso: 'entrar' } : { removed: true, bots: [], revogadoNoFornecedor: false }),
    { entrar: async () => { throw new Error('fechou') } },
  )
  const f2 = new FluxoConectar(s, s.tipos[0], g.deps)
  await f2.confirmar()
  await f2.cancelar()
  assert.deepEqual(g.chamadas.map((c) => c.metodo), ['marketConectar', 'marketContaDesconectar'])
  assert.deepEqual(g.chamadas[1].corpo, { id: 'stripe-9' })
})

test('jeito por chave: pede o valor, guarda pelo cofre do Hub com o nome do campo da ficha e confere', async () => {
  const t = tipo([grupo('ler', { padrao: true })], { tipo: 'oficial_chave', auth: { modo: 'chave', destino: 'header', nome: 'Authorization', comoCriarLeitura: 'Crie uma chave só de leitura.' } })
  const s = servico('stripe', 'Stripe', { contas: [], tipos: [t] })
  const { eventos, deps } = montar(() => ({ connector: conta('stripe-1', 'Stripe', 'stripe', { auth: 'none' }), proximoPasso: 'chave' }))
  const f = new FluxoConectar(s, t, deps)
  await f.confirmar()
  assert.equal(f.passo, 'chave')
  await f.enviarChave('   ')
  assert.equal(f.passo, 'chave')
  await f.enviarChave('segredo-de-teste')
  assert.deepEqual(eventos.filter((e) => e.startsWith('chave')), ['chave:stripe-1:Authorization'])
  assert.equal(f.passo, 'pronto')
})

test('chave recusada pela conferência volta ao passo da chave com o motivo', async () => {
  const t = tipo([grupo('ler', { padrao: true })], { tipo: 'oficial_chave', auth: { modo: 'chave', destino: 'header', nome: 'Authorization', comoCriarLeitura: '' } })
  const s = servico('stripe', 'Stripe', { contas: [], tipos: [t] })
  const { deps } = montar(() => ({ connector: conta('stripe-1', 'Stripe', 'stripe', { auth: 'none' }), proximoPasso: 'chave' }), { verificar: async () => { throw new Error('401') } })
  const f = new FluxoConectar(s, t, deps)
  await f.confirmar()
  await f.enviarChave('errada')
  assert.equal(f.passo, 'chave')
  assert.equal(f.falhaDeEntrada, '401')
})

test('cancelar tenta apagar a conta pela metade mais uma vez se o Hub estiver ocupado', async () => {
  const s = ficha([])
  let desconexoes = 0
  const { deps } = montar((c) => {
    if (c.metodo === 'marketConectar') return { connector: conta('stripe-7', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'entrar' }
    desconexoes++
    if (desconexoes === 1) throw new Error('core_StoreBusy')
    return { removed: true, bots: [], revogadoNoFornecedor: false }
  }, { entrar: async () => { throw new Error('fechou') } })
  const f = new FluxoConectar(s, s.tipos[0], deps)
  await f.confirmar()
  await f.cancelar()
  assert.equal(desconexoes, 2)
})

test('o valor do cabeçalho leva o prefixo da ficha, sem repeti-lo e sem mexer em chave sem prefixo', () => {
  assert.equal(valorDoCabecalho('Bearer ', '  ghp_abc  '), 'Bearer ghp_abc')
  assert.equal(valorDoCabecalho('Bearer ', 'Bearer ghp_abc'), 'Bearer ghp_abc')
  assert.equal(valorDoCabecalho('Bearer ', 'bearer ghp_abc'), 'bearer ghp_abc')
  assert.equal(valorDoCabecalho(null, ' sk_abc '), 'sk_abc')
  assert.equal(valorDoCabecalho(undefined, 'sk_abc'), 'sk_abc')
})

test('login cancelado nunca vira pronto: fica em entrar, sem conferir nem apagar a conta', async () => {
  const s = ficha([])
  const { eventos, deps } = montar(
    (c) => (c.metodo === 'marketConectar' ? { connector: conta('stripe-3', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'entrar' } : { removed: true, bots: [], revogadoNoFornecedor: false }),
    { entrar: async () => false },
  )
  const f = new FluxoConectar(s, s.tipos[0], deps)
  await f.confirmar()
  assert.equal(f.passo, 'entrando')
  assert.equal(eventos.some((e) => e.startsWith('verificar')), false)
})

test('chave salva sem verificação (verified: false) vai a "salva", nunca a "pronto" nem à conferência', async () => {
  const s = ficha([])
  const { chamadas, eventos, deps } = montar(
    (c) => (c.metodo === 'marketConectar' ? { connector: conta('stripe-4', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'chave' } : { removed: true, bots: [], revogadoNoFornecedor: false }),
    { guardarChave: async () => ({ saved: true, verified: false, status: 'saved' }) },
  )
  const tipo = { ...s.tipos[0], auth: { modo: 'chave', nome: 'Authorization', prefixo: 'Bearer ' } } as unknown as typeof s.tipos[0]
  const f = new FluxoConectar(s, tipo, deps)
  await f.confirmar()
  assert.equal(f.passo, 'chave')
  await f.enviarChave('segredo-de-teste')
  assert.equal(f.passo, 'salva')
  assert.equal(eventos.some((e) => e.startsWith('verificar')), false)
  await f.cancelar()
  assert.equal(chamadas.some((c) => c.metodo === 'marketContaDesconectar'), false)
})

test('aviso do Hub depois de gravar a chave aparece no fluxo sem virar erro de gravação', async () => {
  const s = ficha([])
  const { deps } = montar(
    (c) => (c.metodo === 'marketConectar' ? { connector: conta('stripe-5', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'chave' } : { removed: true, bots: [], revogadoNoFornecedor: false }),
    { guardarChave: async () => ({ verified: false, aviso: 'bot_nao_atualizado' }) },
  )
  const tipo = { ...s.tipos[0], auth: { modo: 'chave', nome: 'Authorization', prefixo: 'Bearer ' } } as unknown as typeof s.tipos[0]
  const f = new FluxoConectar(s, tipo, deps)
  await f.confirmar()
  await f.enviarChave('segredo-de-teste')
  assert.equal(f.passo, 'salva')
  assert.equal(f.aviso, 'bot_nao_atualizado')
  assert.equal(f.falhaDeEntrada, null)
})

test('cancelar fecha o login antes de tentar apagar a conta, e apagar falhar não desfaz isso', async () => {
  const s = ficha([])
  const ordem: string[] = []
  let soltar: () => void = () => {}
  const liberar = new Promise<void>((r) => { soltar = r })
  const { deps } = montar((c) => {
    if (c.metodo === 'marketConectar') return { connector: conta('stripe-8', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'entrar' }
    ordem.push('desconectar')
    throw new Error('core_StoreBusy')
  }, { entrar: async () => false, cancelarLogin: async (id) => { await liberar; ordem.push('login:' + id) } })
  const f = new FluxoConectar(s, s.tipos[0], deps)
  await f.confirmar()
  const fim = f.cancelar()
  await new Promise((r) => setImmediate(r))
  assert.deepEqual(ordem, [])
  soltar()
  await fim
  assert.deepEqual(ordem, ['login:stripe-8', 'desconectar', 'desconectar'])
})

test('cancelar com a marca que não chegou ao Hub é falha visível: a conta fica e nada é apagado', async () => {
  const s = ficha([])
  const ordem: string[] = []
  const { deps } = montar((c) => {
    if (c.metodo === 'marketConectar') return { connector: conta('stripe-9', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'entrar' }
    ordem.push('desconectar')
    return {}
  }, { entrar: async () => false, cancelarLogin: async () => { throw new Error('marca_nao_entregue') } })
  const f = new FluxoConectar(s, s.tipos[0], deps)
  await f.confirmar()
  assert.equal(await f.cancelar(), false)
  assert.equal(f.falhaDeEntrada, 'marca_nao_entregue')
  assert.deepEqual(ordem, [], 'sem a marca no Hub nada é apagado')
  assert.equal(f.conta !== null, true, 'a conta fica para tentar cancelar de novo')
})

test('o login venceu e o cancelamento chegou tarde: se apagar a conta falha, a falha de limpeza aparece e um novo cancelar tenta de novo', async () => {
  const s = ficha([])
  let apagando = false
  let apagadas = 0
  const { deps } = montar((c) => {
    if (c.metodo === 'marketConectar') return { connector: conta('stripe-10', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'entrar' }
    if (!apagando) throw new Error('core_StoreBusy')
    apagadas++
    return {}
  }, { entrar: async () => false })
  const f = new FluxoConectar(s, s.tipos[0], deps)
  await f.confirmar()
  assert.equal(await f.cancelar(), false)
  assert.equal(f.limpezaFalhou, true)
  assert.equal(f.falhaDeEntrada, 'core_StoreBusy')
  assert.equal(f.conta !== null, true)
  apagando = true
  assert.equal(await f.cancelar(), true)
  assert.equal(f.limpezaFalhou, false)
  assert.equal(f.conta, null)
  assert.equal(apagadas, 1)
})

test('chave salva sem verificação já está em "salva" enquanto o Hub é relido: cancelar nessa hora não apaga nem cancela nada', async () => {
  const s = ficha([])
  let soltar: () => void = () => {}
  const relendo = new Promise<void>((r) => { soltar = r })
  let relidas = 0
  const { chamadas, eventos, deps } = montar(
    (c) => (c.metodo === 'marketConectar' ? { connector: conta('stripe-6', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'chave' } : { removed: true, bots: [], revogadoNoFornecedor: false }),
    { guardarChave: async () => ({ verified: false }), reler: async () => { if (++relidas > 1) await relendo } },
  )
  const tipo = { ...s.tipos[0], auth: { modo: 'chave', nome: 'Authorization', prefixo: 'Bearer ' } } as unknown as typeof s.tipos[0]
  const f = new FluxoConectar(s, tipo, deps)
  await f.confirmar()
  const envio = f.enviarChave('segredo-de-teste')
  await new Promise((r) => setImmediate(r))
  assert.equal(f.passo, 'salva')
  assert.equal(await f.cancelar(), true)
  assert.equal(chamadas.some((c) => c.metodo === 'marketContaDesconectar'), false)
  assert.equal(eventos.some((e) => e.startsWith('cancelarLogin')), false)
  soltar()
  await envio
  assert.equal(f.passo, 'salva')
})

test('entrar que devolve false deixa a falha visível, e tentar de novo refaz a entrada até ficar pronta', async () => {
  const s = ficha([])
  let entradas = 0
  const { deps } = montar(
    (c) => (c.metodo === 'marketConectar' ? { connector: conta('stripe-7', 'Stripe', 'stripe', { auth: 'signedOut' }), proximoPasso: 'entrar' } : { removed: true, bots: [], revogadoNoFornecedor: false }),
    { entrar: async () => ++entradas > 1 },
  )
  const f = new FluxoConectar(s, s.tipos[0], deps)
  await f.confirmar()
  assert.equal(f.passo, 'entrando')
  assert.notEqual(f.falhaDeEntrada, null)
  await f.entrar()
  assert.equal(f.falhaDeEntrada, null)
  assert.equal(f.passo, 'pronto')
})
