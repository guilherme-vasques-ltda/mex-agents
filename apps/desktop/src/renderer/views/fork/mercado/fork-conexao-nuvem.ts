export type ContaNuvem = {
  nome: string
  permissoesFaltantes: readonly string[] | null
  quemUsa: readonly { id: string; nome: string }[]
}

export type ResultadoInicioNuvem =
  | { tipo: 'indisponivel' | 'falhou' }
  | { tipo: 'pendente'; tentativa: string }

export type EstadoConexaoNuvem =
  | ResultadoInicioNuvem
  | { tipo: 'pronto' | 'expirado' }
  | { tipo: 'ativo'; conta: ContaNuvem }

export type AlvoNuvem =
  | { origem: 'catalogo'; servico: string }
  | { origem: 'conversa'; card: string; conversa: string }

export interface ConexaoNuvem {
  id: string
  nome: string
  estado: EstadoConexaoNuvem
  iniciar: () => Promise<ResultadoInicioNuvem>
  consultar: (tentativa: string) => Promise<EstadoConexaoNuvem>
}
