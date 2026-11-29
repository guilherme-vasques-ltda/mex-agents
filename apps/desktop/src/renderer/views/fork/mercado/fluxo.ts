// Marketplace (fatia 1b): o fluxo de conectar uma conta pela ficha. Sem React nem DOM: só `.ts` nos imports, para os
// testes do Node rodarem direto. O Hub decide (nome, liberações, ficha); aqui só se anda de passo em passo.
import { Observable } from '../../../lib/observable.ts'
import { isMicrosoftLoginPageURL } from '../../../../shared/fork-microsoft-login.ts'
import { mercadoApi, type PedidoConectar } from './api.ts'
import { alternarGrupo, codigoDaRecusa, nomeSugerido, padraoSeguro, planoDeNomes, type CodigoDeRecusa } from './regras.ts'
import type { AppProprio, Conta, ProximoPasso, Servico, TipoConexao } from './tipos.ts'

const mensagem = (e: unknown) => (e instanceof Error ? e.message : String(e))

/** O que o Hub e o login precisam para o fluxo andar; os testes entregam os seus. */
export interface Dependencias {
  cliente(): Promise<import('../../../client/host-client').HostClient>
  /** O login do navegador (`connectorSignIn` → `connectorSignInFinish`); true só com o fim confirmado pelo Hub; desistir volta false. */
  entrar(id: string): Promise<boolean>
  abrirNoNavegador(url: string): void
  /** Desiste do login em andamento: fecha o ouvinte e invalida a tentativa antes de qualquer outra coisa. */
  cancelarLogin(id: string): Promise<void>
  /** `connectorVerify`: devolve o estado que o Hub achou. */
  verificar(id: string): Promise<{ status: string }>
  /** `credentialUpdateConnector`: guarda a chave no cofre do Hub (nunca na tela); verified: false é chave só guardada. */
  guardarChave(id: string, campos: Record<string, string>): Promise<{ verified?: boolean; aviso?: string | null } | null | undefined>
  /** Relê catálogo e contas depois de cada escrita. */
  reler(): Promise<void>
}

/** O valor do cabeçalho: o prefixo da ficha (`Bearer `) mais a chave colada, sem repetir o prefixo se a pessoa já o colou. */
export const valorDoCabecalho = (prefixo: string | null | undefined, valor: string): string => {
  const chave = valor.trim()
  return prefixo && !chave.toLowerCase().startsWith(prefixo.trim().toLowerCase() + ' ') ? `${prefixo}${chave}` : chave
}

export type Passo = 'configurar' | 'entrando' | 'chave' | 'conferindo' | 'pronto' | 'salva'

export interface ErroDoFluxo {
  codigo: CodigoDeRecusa | null
  texto: string
  /** Em qual campo do nome o erro cai (o do nome novo, ou o da 1ª conta). */
  campo: 'nova' | 'primeira' | null
}

const CAMPO_DO_CODIGO: Partial<Record<CodigoDeRecusa, 'nova' | 'primeira'>> = {
  nome_obrigatorio: 'nova', nome_repetido: 'nova', nome_invalido: 'nova', nome_primeira_obrigatorio: 'primeira',
}

/**
 * Conectar uma conta pela ficha (telas 03 a 04): configurar, entrar (login ou chave), conferir e pronto. A conta nasce
 * no Hub ao confirmar; se a pessoa desistir antes do fim, a conta pela metade é desconectada.
 */
export class FluxoConectar extends Observable {
  passo: Passo = 'configurar'
  escolhidos: string[]
  personalizando = false
  nomeDaNova = ''
  nomeDaPrimeira = ''
  erro: ErroDoFluxo | null = null
  /** A chave que o fornecedor recusou, ou o login que falhou: o passo de "Entrar" fala disso. */
  falhaDeEntrada: string | null = null
  /** O cancelamento não conseguiu apagar a conta: ela continua conectada e a tela precisa dizer isso. */
  limpezaFalhou = false
  conta: Conta | null = null
  /** A chave ficou salva, mas o Hub não conseguiu avisar algum bot: a tela diz isso em vez de falhar. */
  aviso: string | null = null
  ocupado = false
  aceitaExecucaoLocal = false
  codigoDispositivo: { codigo: string; url: string } | null = null
  private tentativaDispositivo = 0
  private ticketDispositivo: string | null = null
  private contaExistente = false
  appProprio: AppProprio | null = null
  erroAppProprio = false
  private proximo: ProximoPasso | null = null

  readonly servico: Servico
  readonly tipo: TipoConexao
  readonly cadastro?: { app: AppProprio | null; spaceId: string; redirects: string[] }
  private readonly deps: Dependencias

  constructor(servico: Servico, tipo: TipoConexao, deps: Dependencias, cadastro?: FluxoConectar['cadastro']) {
    super()
    this.servico = servico
    this.tipo = tipo
    this.deps = deps
    this.cadastro = cadastro
    this.appProprio = cadastro?.app ?? null
    this.escolhidos = padraoSeguro(tipo)
    // Da 2ª conta em diante o campo já vem com "Serviço 2" (editável); o Hub segue conferindo o nome.
    this.nomeDaNova = nomeSugerido(servico)
  }

  get nomes() { return planoDeNomes(this.servico) }

  get credencialComEscrita(): boolean {
    return this.tipo.grupos.some((g) => g.imposicao === 'filtro' && this.escolhidos.includes(g.id))
  }

  get execucaoLocal(): boolean { return this.tipo.id === 'outlook.local' || this.tipo.id === 'microsoft-365.local' }

  reentrar(conta: Conta): Promise<void> {
    this.contaExistente = true
    this.conta = conta
    return this.entrar()
  }

  aceitarExecucaoLocal(aceita: boolean) { this.aceitaExecucaoLocal = aceita; this.changed() }

  abrirLoginDispositivo(): void {
    if (this.passo !== 'entrando' || this.falhaDeEntrada || !this.ticketDispositivo || !this.codigoDispositivo) return
    this.deps.abrirNoNavegador(this.codigoDispositivo.url)
  }

  /** Dá para confirmar a configuração: ao menos uma liberação e os nomes que a regra pede preenchidos. */
  get podeContinuar(): boolean {
    if (this.ocupado || this.escolhidos.length === 0) return false
    if (this.execucaoLocal && !this.aceitaExecucaoLocal) return false
    if (this.tipo.auth.modo === 'app_proprio' && this.tipo.auth.configuracao && !this.appProprio?.configurado) return false
    const n = this.nomes
    if (n.pedeNomeDaNova && this.nomeDaNova.trim() === '') return false
    if (n.pedeNomeDaPrimeira && this.nomeDaPrimeira.trim() === '') return false
    return true
  }

  alternar(grupo: string) { this.escolhidos = alternarGrupo(this.tipo, this.escolhidos, grupo); this.erro = null; this.changed() }
  voltarAoPadrao() { this.escolhidos = padraoSeguro(this.tipo); this.erro = null; this.changed() }
  personalizar() { this.personalizando = true; this.changed() }
  nomear(campo: 'nova' | 'primeira', valor: string) {
    if (campo === 'nova') this.nomeDaNova = valor
    else this.nomeDaPrimeira = valor
    if (this.erro?.campo === campo) this.erro = null
    this.changed()
  }

  private falhou(e: unknown): ErroDoFluxo {
    const codigo = codigoDaRecusa(e)
    return { codigo, texto: mensagem(e), campo: codigo ? (CAMPO_DO_CODIGO[codigo] ?? null) : null }
  }

  async escreverAppProprio(dados?: { id: string; chave: string }): Promise<boolean> {
    if (!this.cadastro || this.passo !== 'configurar' || this.ocupado) return false
    const alvo = { servico: this.servico.id, tipo: this.tipo.id, spaceId: this.cadastro.spaceId }
    this.ocupado = true; this.erroAppProprio = false; this.changed()
    try {
      const cliente = await this.deps.cliente()
      this.appProprio = dados
        ? await mercadoApi.salvarAppProprio(cliente, alvo, dados.id, dados.chave)
        : await mercadoApi.removerAppProprio(cliente, alvo)
      return true
    } catch {
      this.erroAppProprio = true
      this.appProprio = null
      try {
        const catalogo = await mercadoApi.catalogo(await this.deps.cliente())
        await this.deps.cliente()
        if (catalogo.spaceId === alvo.spaceId) this.appProprio = catalogo.appsProprios?.[alvo.tipo] ?? null
      } catch { this.appProprio = null }
      return false
    } finally {
      try { await this.deps.reler() } finally { this.ocupado = false; this.changed() }
    }
  }

  /** Passo 1 → 2: o Hub confere nome, ficha e liberações; só a recusa dele vira erro na tela. */
  async confirmar(): Promise<void> {
    if (!this.podeContinuar || this.passo !== 'configurar') return
    this.ocupado = true; this.erro = null; this.changed()
    try {
      const n = this.nomes
      const pedido: PedidoConectar = {
        servico: this.servico.id, tipo: this.tipo.id, liberacoes: this.escolhidos,
        ...(this.cadastro ? { spaceId: this.cadastro.spaceId } : {}),
        ...(this.credencialComEscrita ? { aceitaCredencialComEscrita: true } : {}),
        ...(this.execucaoLocal && this.aceitaExecucaoLocal ? { aceitaExecucaoLocal: true } : {}),
        ...(n.pedeNomeDaNova ? { nome: this.nomeDaNova.trim() } : {}),
        ...(n.pedeNomeDaPrimeira ? { nomePrimeira: this.nomeDaPrimeira.trim() } : {}),
      }
      const r = await mercadoApi.conectar(await this.deps.cliente(), pedido)
      this.conta = r.connector
      this.proximo = r.proximoPasso
      await this.deps.reler()
    } catch (e) {
      this.erro = this.falhou(e)
      this.ocupado = false; this.changed()
      return
    }
    this.ocupado = false
    await this.seguir()
  }

  /** O login (entrar) ou o campo da chave, conforme o Hub mandou. */
  private async seguir(): Promise<void> {
    if (this.proximo === 'chave') { this.passo = 'chave'; this.changed(); return }
    await this.entrar()
  }

  async entrar(): Promise<void> {
    if (!this.conta) return
    this.passo = 'entrando'; this.falhaDeEntrada = null; this.limpezaFalhou = false; this.changed()
    const tentativa = ++this.tentativaDispositivo
    try {
      if (this.execucaoLocal) {
        const cliente = await this.deps.cliente()
        const id = this.conta?.id
        if (!id || tentativa !== this.tentativaDispositivo) return
        if (this.ticketDispositivo) {
          await mercadoApi.cancelarLoginDispositivo(cliente, this.ticketDispositivo)
          if (tentativa !== this.tentativaDispositivo || !this.conta) return
          this.ticketDispositivo = null
        }
        const plano = await mercadoApi.iniciarLoginDispositivo(cliente, id)
        if (tentativa !== this.tentativaDispositivo || !this.conta) {
          await mercadoApi.cancelarLoginDispositivo(cliente, plano.deviceTicket).catch(() => undefined)
          return
        }
        if (plano.callback !== 'device_code' || !isMicrosoftLoginPageURL(plano.url) || !plano.deviceCode || !plano.deviceTicket) {
          throw new Error('microsoft_device_login')
        }
        this.ticketDispositivo = plano.deviceTicket
        this.codigoDispositivo = { codigo: plano.deviceCode, url: plano.url }; this.changed()
        while (tentativa === this.tentativaDispositivo && this.conta) {
          const { status } = await mercadoApi.estadoLoginDispositivo(await this.deps.cliente(), plano.deviceTicket)
          if (tentativa !== this.tentativaDispositivo || !this.conta) return
          if (status !== 'pending') this.ticketDispositivo = null
          if (status === 'authorized') break
          if (status !== 'pending') throw new Error('microsoft_device_login')
          await new Promise((resolve) => setTimeout(resolve, 1500))
        }
        if (tentativa !== this.tentativaDispositivo || !this.conta) return
        await this.deps.reler()
        if (tentativa !== this.tentativaDispositivo || !this.conta) return
        this.passo = 'pronto'
        return
      } else if (!(await this.deps.entrar(this.conta.id))) {
        if (tentativa !== this.tentativaDispositivo || !this.conta) return
        this.falhaDeEntrada = 'login_nao_concluido'; this.changed()
        return
      }
    } catch (e) {
      if (tentativa !== this.tentativaDispositivo || !this.conta) return
      this.falhaDeEntrada = mensagem(e); this.changed()
      return
    } finally {
      if (tentativa === this.tentativaDispositivo) {
        this.codigoDispositivo = null; this.changed()
      }
    }
    await this.conferir()
  }

  async enviarChave(valor: string): Promise<void> {
    const conta = this.conta
    const auth = this.tipo.auth
    if (!conta || auth.modo !== 'chave' || valor.trim() === '') return
    this.falhaDeEntrada = null; this.ocupado = true; this.changed()
    let guardada: Awaited<ReturnType<Dependencias['guardarChave']>>
    try {
      guardada = await this.deps.guardarChave(conta.id, { [auth.nome]: valorDoCabecalho(auth.prefixo, valor) })
    } catch (e) {
      this.falhaDeEntrada = mensagem(e); this.ocupado = false; this.changed()
      return
    }
    this.ocupado = false
    this.aviso = guardada?.aviso ?? null
    if (guardada?.verified === false) {
      this.passo = 'salva'; this.changed()
      await this.deps.reler().catch(() => undefined)
      return
    }
    await this.conferir()
  }

  /** Depois do login ou da chave: pergunta ao Hub se a conta funciona antes de dizer que está conectada. */
  private async conferir(): Promise<void> {
    const conta = this.conta
    if (!conta) return
    this.passo = 'conferindo'; this.changed()
    try {
      const r = await this.deps.verificar(conta.id)
      if (r.status !== 'ready') throw new Error(r.status)
      await this.deps.reler()
      this.passo = 'pronto'
    } catch (e) {
      this.falhaDeEntrada = mensagem(e)
      this.passo = this.proximo === 'chave' ? 'chave' : 'entrando'
    }
    this.changed()
  }

  /** Desistir antes do fim: a conta criada pela metade sai (só o registro dela), sem deixar conta fantasma. */
  async cancelar(): Promise<boolean> {
    const conta = this.conta
    if (!conta || this.passo === 'pronto' || this.passo === 'salva') return true
    try {
      if (this.execucaoLocal) {
        this.tentativaDispositivo++
        this.codigoDispositivo = null
        this.changed()
        if (this.ticketDispositivo) {
          await mercadoApi.cancelarLoginDispositivo(await this.deps.cliente(), this.ticketDispositivo)
          this.ticketDispositivo = null
        }
      } else {
        await this.deps.cancelarLogin(conta.id)
      }
    } catch (e) {
      this.falhaDeEntrada = mensagem(e); this.changed()
      return false
    }
    if (this.contaExistente) {
      await this.deps.reler()
      this.conta = null
      return true
    }
    // Hub ocupado ou link caído: uma segunda tentativa; se ainda assim falhar, a conta segue conectada e a falha aparece.
    let falha: unknown = null
    for (let tentativa = 0; tentativa < 2 && (tentativa === 0 || falha !== null); tentativa++) {
      try { await mercadoApi.desconectar(await this.deps.cliente(), conta.id); falha = null } catch (e) { falha = e }
    }
    await this.deps.reler()
    if (falha !== null) {
      this.falhaDeEntrada = mensagem(falha); this.limpezaFalhou = true; this.changed()
      return false
    }
    this.conta = null
    this.limpezaFalhou = false
    return true
  }
}
