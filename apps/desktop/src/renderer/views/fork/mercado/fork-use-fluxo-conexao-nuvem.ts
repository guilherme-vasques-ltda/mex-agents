import { useRef, useState } from 'react'
import type { ConexaoNuvem, EstadoConexaoNuvem } from './fork-conexao-nuvem.ts'

export function useFluxoConexaoNuvem(conexao: ConexaoNuvem) {
  const [resposta, setResposta] = useState<{ base: EstadoConexaoNuvem; estado: EstadoConexaoNuvem }>()
  const estado = resposta?.base === conexao.estado ? resposta.estado : conexao.estado
  const [ocupado, setOcupado] = useState(false)
  const ocupadoAgora = useRef(false)
  const [erroConsulta, setErroConsulta] = useState(false)

  const enviar = async () => {
    if (ocupadoAgora.current || estado.tipo === 'indisponivel' || estado.tipo === 'ativo') return
    const pendente = estado.tipo === 'pendente'
    ocupadoAgora.current = true
    setOcupado(true)
    setErroConsulta(false)
    try {
      const atualizado = pendente ? await conexao.consultar(estado.tentativa) : await conexao.iniciar()
      setResposta({ base: conexao.estado, estado: atualizado })
    } catch {
      if (pendente) setErroConsulta(true)
      else setResposta({ base: conexao.estado, estado: { tipo: 'falhou' } })
    } finally {
      ocupadoAgora.current = false
      setOcupado(false)
    }
  }


  return { estado, ocupado, erroConsulta, enviar }
}
