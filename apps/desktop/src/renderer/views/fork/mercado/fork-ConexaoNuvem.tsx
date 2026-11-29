import { createContext, useContext } from 'react'
import { Button, Spinner } from '../../../components/Controls'
import { HStack, VStack } from '../../../components/Stack'
import { Text } from '../../../components/Text'
import { superficieIdioma, useIdioma, useT } from '../../../lib/fork-i18n/estado'
import { Aviso, LogoServico } from './pecas'
import type { SubstituicaoNuvem } from './fork-catalogo-nuvem.ts'
import { useFluxoConexaoNuvem } from './fork-use-fluxo-conexao-nuvem'
import type { AlvoNuvem, ConexaoNuvem } from './fork-conexao-nuvem.ts'

export const ConexoesNuvem = createContext<{
  conexao: (alvo: AlvoNuvem) => ConexaoNuvem | null
  substituicoes?: readonly SubstituicaoNuvem[]
} | null>(null)

export function useConexaoNuvem(alvo: AlvoNuvem | null) {
  const conexoes = useContext(ConexoesNuvem)
  return alvo ? conexoes?.conexao(alvo) ?? null : null
}

export function CartaoConexaoNuvem({ conexao }: { conexao: ConexaoNuvem }) {
  const t = useT()
  const idioma = useIdioma()
  const { estado, ocupado, erroConsulta, enviar } = useFluxoConexaoNuvem(conexao)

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
