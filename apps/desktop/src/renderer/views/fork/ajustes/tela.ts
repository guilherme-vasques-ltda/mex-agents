// ajustes-tela-01: Ajustes é uma tela, como Rotinas, não mais
// uma folha. Este modelo, sem DOM nem React, diz se a tela está aberta, em que página e em que aba. Abrir
// Ajustes fecha Rotinas (um lugar atual por vez): quem liga as duas telas é AjustesTela.tsx.
import { Observable } from '../../../lib/observable.ts'
import { GRUPOS, PAGINAS_ANTIGAS, resolverDestino, type Aba, type GrupoId, type SettingsPage } from './mapa.ts'

export type { Aba, GrupoId, SettingsPage }

/** As abas de cada grupo (a lista do cabeçalho). Grupo sem abas (Geral, Ajuda e sobre) fica inteiro. */
export const abasDe: Partial<Record<GrupoId, readonly Aba[]>> = Object.fromEntries(GRUPOS.filter((g) => g.abas.length > 1).map((g) => [g.id, g.abas]))

export class TelaAjustes extends Observable {
  /** O grupo aberto; `null` com a tela fechada. */
  grupo: GrupoId | null = null
  /** No celular: a lista de grupos aberta, sem página (o CSS só a usa em tela estreita). */
  lista = false
  /** O sub-seletor do Uso (Por conta / Por modelo / Por bot); `null` fora dele. */
  sub: string | null = null
  /** A última aba de cada grupo nesta sessão do app. */
  #abas = new Map<GrupoId, string>()
  /** O que já havia ao abrir (Rotinas aberta): fecha antes. */
  aoAbrir: () => void = () => {}
  /** Devolve o foco ao fechar pelo Voltar ou pelo Esc (o DOM fica com a tela). */
  aoFechar: () => void = () => {}

  get open() { return this.grupo !== null }

  /** A aba mostrada: a pedida, senão a última da sessão, senão a primeira; `null` em grupo sem abas. */
  get aba(): string | null {
    const lista = this.grupo ? abasDe[this.grupo] : undefined
    if (!lista?.length || !this.grupo) return null
    const salva = this.#abas.get(this.grupo)
    return lista.some((a) => a.id === salva) ? salva! : lista[0]!.id
  }

  /** Abre pelo id antigo de página (e a aba antiga) ou por um grupo; sem pedido, abre Geral e, no celular, a lista. */
  show(page?: SettingsPage | GrupoId, aba?: string) {
    this.aoAbrir()
    this.ir(page, aba)
  }

  /** Vai a outro id antigo ou grupo dentro da tela aberta (os links entre páginas): como `show`, sem fechar o lugar atual. */
  ir(page?: SettingsPage | GrupoId, aba?: string) {
    const destino = resolverDestino(page ?? 'general', aba)
    this.grupo = destino.grupo
    this.lista = page === undefined
    this.sub = destino.sub
    // Um id antigo (ou uma aba pedida) já diz a aba; um grupo novo sem aba reabre a última da sessão.
    const explicita = aba !== undefined || (page !== undefined && (PAGINAS_ANTIGAS as string[]).includes(page))
    if (explicita && destino.aba && !this.#lembrar(destino.grupo, destino.aba)) this.#abas.delete(destino.grupo)
    this.changed()
  }

  /** Troca de grupo dentro da tela aberta (e fecha a lista do celular). */
  setGrupo(grupo: GrupoId) {
    if (!this.open || (this.grupo === grupo && !this.lista)) return
    this.grupo = grupo
    this.lista = false
    this.sub = null
    this.changed()
  }

  /** O Voltar do celular: da página à lista. */
  abrirLista() {
    if (!this.open || this.lista) return
    this.lista = true
    this.changed()
  }

  setAba(aba: string) {
    if (!this.grupo || !this.#lembrar(this.grupo, aba)) return
    this.changed()
  }

  setSub(sub: string) {
    if (!this.open || this.sub === sub) return
    this.sub = sub
    this.changed()
  }

  /** `restoreFocus`: Voltar e Esc devolvem o foco; ir a outro lugar (um space, Rotinas, uma notificação) não. */
  close(restoreFocus = true) {
    if (!this.open) return
    this.grupo = null
    this.lista = false
    this.changed()
    if (restoreFocus) this.aoFechar()
  }

  #lembrar(grupo: GrupoId, aba: string) {
    if (!abasDe[grupo]?.some((a) => a.id === aba)) return false
    this.#abas.set(grupo, aba)
    return true
  }
}

export const settingsScreen = new TelaAjustes()

/** O Voltar do cabeçalho e o Esc fazem a mesma coisa: voltar à conversa (ou ao editor, ou ao space); no celular, da página à lista antes. */
export const voltarDosAjustes = (tela: TelaAjustes = settingsScreen, estreita = false) => { if (estreita && !tela.lista) tela.abrirLista(); else tela.close() }

/**
 * O nome que a lateral dos Ajustes mostra no cabeçalho do primeiro grupo: o do Space ativo no seletor do topo.
 * `null` com o Pessoal aberto (nenhum Space ativo): aí a lateral usa o rótulo "Pessoal". O `record` pode ainda não
 * ter chegado; a lista de Spaces do computador dele cobre esse intervalo.
 */
export function nomeDoSpaceAtivo(ativo: { spaceId: string; record: { name: string } | null } | null, spaces: readonly { id: string; name: string }[] | undefined): string | null {
  if (!ativo) return null
  const nome = (ativo.record?.name ?? spaces?.find((s) => s.id === ativo.spaceId)?.name ?? '').trim()
  return nome || null
}
