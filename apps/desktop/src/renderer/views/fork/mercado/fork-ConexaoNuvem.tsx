import { createContext, useContext, useRef, useState } from 'react'
import { Button, Spinner } from '../../../components/Controls'
import { HStack, VStack } from '../../../components/Stack'
import { Text } from '../../../components/Text'
import { superficieIdioma, useIdioma, useT } from '../../../lib/fork-i18n/estado'
import { Aviso, LogoServico } from './pecas'
import type { AlvoNuvem, ConexaoNuvem, EstadoConexaoNuvem } from './fork-conexao-nuvem.ts'

export const ConexoesNuvem = createContext<((alvo: AlvoNuvem) => ConexaoNuvem | null) | null>(null)

export function useConexaoNuvem(alvo: AlvoNuvem | null) {
  const conexoes = useContext(ConexoesNuvem)
  return alvo ? conexoes?.(alvo) ?? null : null
}

export function CartaoConexaoNuvem({ conexao }: { conexao: ConexaoNuvem }) {
  const t = useT()
  const idioma = useIdioma()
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

  return (
    <VStack gap={12} className="request-card idioma-superficie" {...superficieIdioma(idioma)}>
      <HStack gap={12}>
        <LogoServico nome={conexao.nome} />
        <VStack gap={2} grow>
          <Text size="caption" weight="semibold" tone="secondary">{t('mercado.nuvem.titulo')}</Text>
          <Text size="body" weight="semibold" dir="auto">{conexao.nome}</Text>
        </VStack>
      </HStack>
      {estado.tipo === 'ativo' ? (
        <VStack gap={6} role="status">
          <Text size="callout" tone="text" dir="auto">{estado.conta.nome}</Text>
          {estado.conta.permissoesFaltantes === null ? <Aviso>{t('mercado.nuvem.permissoesNaoConfirmadas')}</Aviso>
            : estado.conta.permissoesFaltantes.length > 0 ? <Aviso alerta>
            {t('mercado.nuvem.parcial', { permissoes: estado.conta.permissoesFaltantes.join(', ') })}
          </Aviso> : null}
          <Text size="callout" tone="secondary" dir="auto">{estado.conta.quemUsa.length > 0
            ? t('mercado.nuvem.quemUsa', { bots: estado.conta.quemUsa.map((bot) => bot.nome).join(', ') })
            : t('mercado.nuvem.semBots')}</Text>
        </VStack>
      ) : estado.tipo === 'indisponivel' ? <Aviso>{t('mercado.nuvem.indisponivel')}</Aviso> : (
        <>
          {estado.tipo === 'pendente' ? <Text size="callout" tone="secondary" role="status">{t('mercado.nuvem.pendente')}</Text>
            : <Aviso>{t('mercado.nuvem.privacidade')}</Aviso>}
          {estado.tipo === 'expirado' ? <Aviso alerta>{t('mercado.nuvem.expirado')}</Aviso> : null}
          {estado.tipo === 'falhou' || erroConsulta ? <Aviso alerta>{t('mercado.nuvem.falhou')}</Aviso> : null}
          <HStack gap={8}>
            <Button disabled={ocupado} onClick={() => void enviar()}>{t(estado.tipo === 'pendente' ? (erroConsulta ? 'mercado.catalogo.tentar' : 'mercado.nuvem.conferir')
              : estado.tipo === 'expirado' ? 'mercado.acao.reconectar'
              : estado.tipo === 'falhou' ? 'mercado.catalogo.tentar' : 'mercado.acao.conectar')}</Button>
            {ocupado ? <Spinner /> : null}
          </HStack>
        </>
      )}
    </VStack>
  )
}
