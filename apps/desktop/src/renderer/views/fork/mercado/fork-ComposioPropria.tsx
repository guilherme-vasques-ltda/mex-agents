import { createContext, useContext, useId, useState } from 'react'
import type { HostClient } from '../../../client/host-client.ts'
import { Button, Spinner } from '../../../components/Controls'
import { HStack, VStack } from '../../../components/Stack'
import { Text } from '../../../components/Text'
import { superficieIdioma, useIdioma, useT } from '../../../lib/fork-i18n/estado'
import { Aviso } from './pecas'
import { useComposioPropria } from './fork-composio-propria.ts'

/** O Hub e o Space da página aberta. Sem ele (vitrine, teste), o cartão não aparece. */
export const ComposioPropriaOrigem = createContext<{
  client: HostClient | null; spaceId?: string; hubId: string | null
  /** Os apps que já têm conta no Space (lidos do Hub com as contas). */
  nosBots?: readonly string[]
  /** Relê as contas depois de ligar um app. */
  reler?: () => Promise<void>
} | null>(null)

export function CartaoComposioPropria() {
  const origem = useContext(ComposioPropriaOrigem)
  return origem?.client ? <Cartao key={`${origem.hubId ?? ''}\u0000${origem.spaceId ?? ''}`} client={origem.client} spaceId={origem.spaceId} hubId={origem.hubId}
    lidos={origem.nosBots ?? []} reler={origem.reler} /> : null
}

function Cartao({ client, spaceId, hubId, lidos, reler }: {
  client: HostClient; spaceId?: string; hubId: string | null; lidos: readonly string[]; reler?: () => Promise<void>
}) {
  const t = useT()
  const idioma = useIdioma()
  const { estado, erro, ocupado, salvar, remover, nosBots, usarNosBots } = useComposioPropria(client, spaceId, hubId, reler)
  const [chave, setChave] = useState('')
  const idErro = useId()
  const chaveInvalida = erro === 'chave_recusada' || erro === 'chave_formato'
  if (!estado && !erro) {
    return (
      <HStack gap={8} className="request-card idioma-superficie" role="status" {...superficieIdioma(idioma)}>
        <Spinner />
        <Text size="callout" tone="secondary">{t('mercado.propria.carregando')}</Text>
      </HStack>
    )
  }

  return (
    <VStack gap={12} className="request-card idioma-superficie" {...superficieIdioma(idioma)}>
      <VStack gap={2}>
        <Text size="body" weight="semibold" tone="text">{t('mercado.propria.titulo')}</Text>
        <Text size="callout" tone="secondary">{t('mercado.propria.sub')}</Text>
      </VStack>
      {estado?.configurada ? (
        <VStack gap={8} role="status">
          <Text size="callout" tone="text">{t('mercado.propria.ativa', { final: estado.final ?? '' })}</Text>
          <Aviso>{t('mercado.propria.semVolta')}</Aviso>
          <Text size="callout" weight="semibold" tone="secondary">{t('mercado.propria.apps')}</Text>
          {estado.apps.length === 0 && !estado.erro ? <Text size="callout" tone="secondary">{t('mercado.propria.semApps')}</Text> : null}
          {estado.apps.map((app) => (
            <HStack key={app.toolkit} gap={8}>
              <Text size="callout" tone="text" dir="auto">{app.nome}</Text>
              <Text size="caption" tone="secondary">{t('mercado.propria.contagem', { ativas: String(app.ativas), expiradas: String(app.expiradas) })}</Text>
              {nosBots.includes(app.toolkit) || lidos.includes(app.toolkit)
                ? <Text size="caption" tone="secondary" role="status">{t('mercado.propria.ligado')}</Text>
                : app.ativas === 1 ? <Button kind="secondary" disabled={ocupado} onClick={() => void usarNosBots(app.toolkit)}>{t('mercado.propria.ligar')}</Button>
                : app.ativas > 1 ? <Text size="caption" tone="secondary">{t('mercado.propria.erro.app_com_varias_contas')}</Text> : null}
            </HStack>
          ))}
        </VStack>
      ) : (
        <VStack gap={6}>
          <input className="mercado-campo mercado-mono" type="password" autoComplete="off" spellCheck={false} value={chave}
            placeholder={t('mercado.propria.placeholder')} aria-label={t('mercado.propria.campo')}
            aria-invalid={chaveInvalida || undefined} aria-describedby={chaveInvalida ? idErro : undefined} onChange={(e) => setChave(e.target.value)} />
          <Text size="caption" tone="secondary">{t('mercado.propria.cofre')}</Text>
        </VStack>
      )}
      {erro ? <Aviso alerta id={idErro}>{t(`mercado.propria.erro.${erro}` as 'mercado.propria.erro.outro')}</Aviso> : null}
      <HStack gap={8}>
        {estado?.configurada
          ? <Button kind="secondary" disabled={ocupado} onClick={() => void remover()}>{t('mercado.propria.remover')}</Button>
          : <Button disabled={ocupado || chave.trim() === ''} onClick={() => void salvar(chave).then((ok) => { if (ok) setChave('') })}>{t('mercado.propria.salvar')}</Button>}
        {ocupado ? <Spinner /> : null}
      </HStack>
    </VStack>
  )
}
