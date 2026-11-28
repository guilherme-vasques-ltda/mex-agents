// O login de conector em andamento e o cancelamento dele. Sem React nem DOM: só `.ts` nos imports, para os testes do Node
// rodarem direto. A regra: cancelar só termina com sucesso quando o Hub confirmou a marca de cancelado da tentativa, e
// todo cancelar da mesma tentativa espera a MESMA entrega; uma resposta velha nunca mexe numa tentativa nova.

export interface Login {
  id: string
  nonce: string
  /** O número do ouvinte do app, quando houve um; `null` sem ouvinte. */
  tentativa: number | null
  /** Cancelar começou: nada mais nesta tentativa abre página nem conclui. */
  cancelando: boolean
}

export class LoginEmAndamento {
  atual: Login | null = null
  private readonly entregas = new Map<string, Promise<void>>()

  iniciar(id: string, nonce: string): Login {
    const login: Login = { id, nonce, tentativa: null, cancelando: false }
    this.atual = login
    return login
  }

  /** A tentativa ainda é a atual e ninguém a cancelou. */
  vale(login: Login): boolean {
    return this.atual === login && !login.cancelando
  }

  /** Fim da tentativa (concluiu, falhou ou o cancelamento foi confirmado): só limpa se ela ainda é a atual. */
  encerrar(login: Login) {
    if (this.atual === login) this.atual = null
  }

  /**
   * Fecha o ouvinte e entrega a marca ao Hub. Falha se a marca não foi confirmada, e a tentativa continua cancelada
   * (o ouvinte já está fechado) para uma nova chamada reenviar a marca. Duas chamadas ao mesmo tempo esperam a mesma
   * entrega: nenhuma volta antes da confirmação.
   */
  async cancelar(id: string, entregar: (nonce: string) => Promise<void>, fecharOuvinte: (tentativa: number) => void): Promise<void> {
    const login = this.atual
    if (!login || login.id !== id) return
    login.cancelando = true
    let entrega = this.entregas.get(login.nonce)
    if (!entrega) {
      const nova = (async () => entregar(login.nonce))()
      if (login.tentativa !== null) fecharOuvinte(login.tentativa)
      entrega = nova
      this.entregas.set(login.nonce, nova)
      nova.then(
        () => { this.entregas.delete(login.nonce); this.encerrar(login) },
        () => { this.entregas.delete(login.nonce) },
      )
    }
    await entrega
  }
}
