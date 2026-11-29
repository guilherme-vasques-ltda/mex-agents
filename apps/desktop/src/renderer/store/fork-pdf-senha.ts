// Pedido da senha de um PDF anexado: o envio espera a resposta do diálogo. A senha nunca fica aqui, nem no cache ou no
// espelho; só o nome do arquivo e a função que a leva ao Hub.
import { Observable } from '../lib/observable.ts'

export type ResultadoSenha = 'aberto' | 'errada' | 'limite' | 'falhou'

type Pedido = { id: number; nome: string; tentar: (senha: string) => Promise<ResultadoSenha>; concluir: () => void }

class PdfSenha extends Observable {
  private fila: Pedido[] = []
  private proximo = 0

  get atual(): { id: number; nome: string } | null {
    const pedido = this.fila[0]
    return pedido ? { id: pedido.id, nome: pedido.nome } : null
  }

  /** Resolve quando o PDF abriu ou o usuário preferiu enviar sem a senha. */
  pedir(nome: string, tentar: Pedido['tentar']): Promise<void> {
    return new Promise((concluir) => {
      this.fila.push({ id: ++this.proximo, nome, tentar, concluir })
      this.changed()
    })
  }

  async enviar(senha: string): Promise<ResultadoSenha> {
    const pedido = this.fila[0]
    if (!pedido) return 'falhou'
    const resultado = await pedido.tentar(senha).catch((): ResultadoSenha => 'falhou')
    if (resultado === 'aberto') this.encerrar(pedido)
    return resultado
  }

  pular() {
    const pedido = this.fila[0]
    if (pedido) this.encerrar(pedido)
  }

  private encerrar(pedido: Pedido) {
    this.fila = this.fila.filter((p) => p !== pedido)
    pedido.concluir()
    this.changed()
  }
}

export const pdfSenha = new PdfSenha()
