// A conta própria do Composio no Space aberto: lê a projeção do Hub, salva e remove a chave. A regra fica no Hub.
import { useEffect, useRef, useState } from 'react'
import type { HostClient } from '../../../client/host-client.ts'
import { mercadoApi, type ComposioPropria } from './api.ts'

const CODIGOS = ['chave_recusada', 'composio_indisponivel', 'resposta_invalida', 'chave_formato', 'cofre_trancado'] as const

/** O código estável do erro do Hub (`chave_recusada: ...`), ou `outro`. */
export function codigoDaFalha(e: unknown): string {
  const codigo = (e instanceof Error ? e.message : String(e)).match(/^([a-z_]+):/)?.[1]
  return CODIGOS.find((c) => c === codigo) ?? 'outro'
}

export function useComposioPropria(client: HostClient | null, spaceId: string | undefined) {
  const [estado, setEstado] = useState<ComposioPropria | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [ocupado, setOcupado] = useState(false)
  const vez = useRef(0)

  useEffect(() => {
    setEstado(null)
    setErro(null)
    if (!client) return
    const esta = ++vez.current
    mercadoApi.composioPropria(client, spaceId)
      .then((lido) => { if (vez.current === esta) setEstado(lido) })
      .catch((e: unknown) => { if (vez.current === esta) setErro(codigoDaFalha(e)) })
  }, [client, spaceId])

  const fazer = async (acao: (c: HostClient) => Promise<ComposioPropria>) => {
    if (!client || ocupado) return false
    const esta = ++vez.current
    setOcupado(true)
    setErro(null)
    try {
      const novo = await acao(client)
      if (vez.current === esta) setEstado(novo)
      return true
    } catch (e) {
      if (vez.current === esta) setErro(codigoDaFalha(e))
      return false
    } finally {
      setOcupado(false)
    }
  }

  return {
    estado,
    erro: erro ?? estado?.erro ?? null,
    ocupado,
    salvar: (chave: string) => fazer((c) => mercadoApi.composioPropriaSalvar(c, chave, spaceId)),
    remover: () => fazer((c) => mercadoApi.composioPropriaRemover(c, spaceId)),
  }
}
