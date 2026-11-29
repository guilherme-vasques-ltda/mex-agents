import type { Servico } from './tipos.ts'

export interface SubstituicaoNuvem {
  gerenciado: string
  proprios: readonly string[]
}

export function separarAvancados(
  servicos: readonly Servico[],
  substituicoes: readonly SubstituicaoNuvem[],
  disponivel: (id: string) => boolean,
) {
  const registrados = new Map(servicos.map((s) => [s.id, s]))
  const ids = new Set<string>()

  for (const substituicao of substituicoes) {
    const ficha = registrados.get(substituicao.gerenciado)
    if (ficha?.fonte !== 'composio' || ficha.emBreve !== null || !ficha.conectavel || !ficha.conferenciaVigente || !disponivel(ficha.id)) continue
    for (const id of substituicao.proprios) {
      if (registrados.get(id)?.fonte === 'mexerica') ids.add(id)
    }
  }

  return {
    lista: servicos.filter((s) => !ids.has(s.id)),
    avancados: servicos.filter((s) => ids.has(s.id)),
  }
}
