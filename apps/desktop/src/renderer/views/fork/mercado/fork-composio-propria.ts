// A conta própria do Composio no Space aberto: lê a projeção do Hub, salva e remove a chave. A regra fica no Hub.
import { useEffect, useRef, useState } from 'react'
import type { HostClient } from '../../../client/host-client.ts'
import { mercadoApi, type ComposioPropria } from './api.ts'

const CODIGOS = [
  'chave_recusada', 'composio_indisponivel', 'resposta_invalida', 'chave_formato', 'cofre_trancado',
  'app_sem_conta', 'app_com_varias_contas', 'pedido_recusado', 'composio_sem_chave',
] as const

/** O código estável do erro do Hub (`chave_recusada: ...`), ou `outro`. */
export function codigoDaFalha(e: unknown): string {
  const codigo = (e instanceof Error ? e.message : String(e)).match(/^([a-z_]+):/)?.[1]
  return CODIGOS.find((c) => c === codigo) ?? 'outro'
}

export function useComposioPropria(client: HostClient | null, spaceId: string | undefined, hubId: string | null, reler?: () => Promise<void>) {
  const [estado, setEstado] = useState<ComposioPropria | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [ocupado, setOcupado] = useState(false)
  const [nosBots, setNosBots] = useState<string[]>([])
  const leitura = useRef(0)
  const gravadas = useRef(0)
  const origem = `${hubId ?? ''}\u0000${spaceId ?? ''}`
  const origemVista = useRef(origem)

  useEffect(() => {
    origemVista.current = origem
    setEstado(null)
    setErro(null)
    setNosBots([])
    if (!client) return
    const esta = ++leitura.current
    const antes = gravadas.current
    const vale = () => leitura.current === esta && gravadas.current === antes
    mercadoApi.composioPropria(client, spaceId)
      .then((lido) => { if (vale()) setEstado(lido) })
      .catch((e: unknown) => { if (vale()) setErro(codigoDaFalha(e)) })
  }, [client, spaceId, origem])

  const fazer = async (acao: (c: HostClient) => Promise<ComposioPropria>) => {
    if (!client || ocupado) return false
    const daOrigem = origem
    setOcupado(true)
    setErro(null)
    try {
      const novo = await acao(client)
      if (origemVista.current === daOrigem) {
        gravadas.current++
        setEstado(novo)
        setErro(null)
      }
      return true
    } catch (e) {
      if (origemVista.current === daOrigem) setErro(codigoDaFalha(e))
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
    nosBots,
    usarNosBots: async (app: string) => {
      if (!client || ocupado || !estado) return
      const daOrigem = origem
      setOcupado(true)
      setErro(null)
      try {
        await mercadoApi.composioPropriaConectar(client, app, spaceId)
        if (origemVista.current === daOrigem) setNosBots((lista) => lista.includes(app) ? lista : [...lista, app])
        await reler?.()
      } catch (e) {
        if (origemVista.current === daOrigem) setErro(codigoDaFalha(e))
      } finally {
        setOcupado(false)
      }
    },
  }
}
