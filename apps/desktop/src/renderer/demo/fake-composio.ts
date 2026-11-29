import type { ConexaoNuvem, ResultadoInicioNuvem, EstadoConexaoNuvem } from '../views/fork/mercado/fork-conexao-nuvem.ts'

type Situacao = 'ativa' | 'expirada' | 'semSessao' | 'semAcesso' | 'desligada' | 'pendente'

export function composioSimulado(situacao: Situacao, nome = 'Google'): ConexaoNuvem {
  const indisponivel = situacao === 'semSessao' || situacao === 'semAcesso' || situacao === 'desligada'
  let atual: string | undefined
  let ultima = 0

  return {
    id: `demo:${nome}:${situacao}`,
    nome,
    estado: { tipo: indisponivel ? 'indisponivel' : situacao === 'expirada' ? 'expirado' : 'pronto' },
    iniciar: async (): Promise<ResultadoInicioNuvem> => {
      if (indisponivel) return { tipo: 'indisponivel' }
      atual = `tentativa-${++ultima}`
      return { tipo: 'pendente', tentativa: atual }
    },
    consultar: async (tentativa): Promise<EstadoConexaoNuvem> => {
      if (indisponivel || !atual || tentativa !== atual) return { tipo: 'indisponivel' }
      if (situacao === 'pendente') return { tipo: 'pendente', tentativa }
      return {
        tipo: 'ativo',
        conta: {
          nome: `${nome} 1`,
          permissoesFaltantes: null,
          quemUsa: [{ id: 'bot-exemplo', nome: 'Berga' }],
        },
      }
    },
  }
}

export const substituicoesComposioSimulado = [
  { gerenciado: 'google-gerenciado', proprios: ['gmail', 'google-agenda', 'google-drive', 'google-docs', 'google-planilhas'] },
  { gerenciado: 'microsoft-gerenciado', proprios: ['outlook', 'microsoft-365'] },
]
