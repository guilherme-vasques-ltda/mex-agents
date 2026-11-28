// O login de conector em andamento e o cancelamento dele. Sem React nem DOM: só .ts nos imports, para os testes do Node
// rodarem direto.
//
// Regras:
// - cancelar só termina com sucesso quando o Hub confirmou a marca de cancelado da tentativa; todo cancelar da mesma
//   tentativa espera a MESMA entrega;
// - uma tentativa cancelada e ainda sem a marca confirmada nunca sai do estado por outro caminho (conclusão, erro ou
//   tentativa nova): ela fica pendente até a marca ser confirmada, e o próximo cancelar a reenvia;
// - uma resposta velha nunca mexe numa tentativa nova;
// - depois de cada espera por cliente, comCliente confere que a tentativa ainda vale e despacha a chamada ao Hub na
//   mesma fatia síncrona;
// - antes do commit no Hub a marca de cancelado manda; depois dele o commit manda e o cancelar faz a limpeza.

export interface Login {
  id: string
  nonce: string
  /** O número do ouvinte do app, quando houve um; null sem ouvinte. */
  tentativa: number | null
  /** Cancelar começou: nada mais nesta tentativa abre página nem conclui. */
  cancelando: boolean
  /** O Hub confirmou a marca de cancelado. */
  confirmada: boolean
}

/** A tentativa deixou de valer (cancelada ou trocada) antes de uma chamada ao Hub: nada foi chamado. */
export class LoginAbortado extends Error {
  constructor() {
    super('login_abortado')
  }
}

export class LoginEmAndamento {
  atual: Login | null = null
  private readonly entregas = new Map<string, Promise<void>>()
  private readonly pendentes = new Map<string, Login>()

  iniciar(id: string, nonce: string): Login {
    const login: Login = { id, nonce, tentativa: null, cancelando: false, confirmada: false }
    this.atual = login
    return login
  }

  /** A tentativa ainda é a atual e ninguém a cancelou. */
  vale(login: Login): boolean {
    return this.atual === login && !login.cancelando
  }

  /**
   * Fim da tentativa (concluiu ou falhou): só limpa se ela ainda é a atual e não tem cancelamento por confirmar; com
   * a marca pendente ela fica, para o próximo cancelar reenviá-la.
   */
  encerrar(login: Login) {
    if (this.atual !== login) return
    if (login.cancelando && !login.confirmada) return
    this.atual = null
  }

  /**
   * Espera o cliente, confere a tentativa e despacha a chamada ao Hub na mesma fatia síncrona, sem await entre a
   * conferência e o despacho: se a tentativa não vale mais, aborta sem que `chamar` rode.
   */
  async comCliente<T, R>(login: Login, obter: () => Promise<T>, chamar: (cliente: T) => R | Promise<R>): Promise<R> {
    const cliente = await obter()
    if (!this.vale(login)) throw new LoginAbortado()
    return chamar(cliente)
  }

  /**
   * Fecha o ouvinte e entrega a marca ao Hub, para a tentativa atual e para qualquer outra do mesmo conector que
   * ainda esteja com a marca por confirmar. Falha se alguma marca não foi confirmada; o ouvinte já está fechado e um
   * novo cancelar reenvia.
   */
  async cancelar(id: string, entregar: (nonce: string) => Promise<void>, fecharOuvinte: (tentativa: number) => void): Promise<void> {
    const alvos = [...this.pendentes.values()].filter((l) => l.id === id)
    if (this.atual && this.atual.id === id && !alvos.includes(this.atual)) alvos.push(this.atual)
    await Promise.all(alvos.map((login) => this.entregarMarca(login, entregar, fecharOuvinte)))
  }

  private entregarMarca(login: Login, entregar: (nonce: string) => Promise<void>, fecharOuvinte: (tentativa: number) => void): Promise<void> {
    login.cancelando = true
    const existente = this.entregas.get(login.nonce)
    if (existente) return existente
    this.pendentes.set(login.nonce, login)
    const nova = (async () => entregar(login.nonce))()
    if (login.tentativa !== null) fecharOuvinte(login.tentativa)
    this.entregas.set(login.nonce, nova)
    nova.then(
      () => {
        login.confirmada = true
        this.entregas.delete(login.nonce)
        this.pendentes.delete(login.nonce)
        this.encerrar(login)
      },
      () => { this.entregas.delete(login.nonce) },
    )
    return nova
  }
}
