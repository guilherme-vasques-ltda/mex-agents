// A confirmação do login de uma conta de cartão: o navegador não prova qual conta entrou, então o dono confirma ou desfaz.
// O cartão e Minhas contas mostram a mesma peça; quem confere a geração e grava é o Hub.
import { useState } from 'react'
import { Button, Spinner } from '../../../components/Controls'
import { HStack, VStack } from '../../../components/Stack'
import { Text } from '../../../components/Text'
import { useT } from '../../../lib/fork-i18n/estado'
import { useStore } from '../../../store/context'
import { confirmarLogin } from './estado'
import { Erro, frasesDaRecusa } from './pecas'
import { listaDeNomes } from './regras'

export function ConfirmarLogin({ entryId, revisao, geracao, servico, bots, aoDecidir }: {
  entryId: string
  revisao?: number
  geracao: string
  servico: string
  bots: readonly string[]
  aoDecidir?: () => void
}) {
  const store = useStore()
  const t = useT()
  const [enviando, setEnviando] = useState(false)
  const [erro, setErro] = useState<unknown>(null)
  const decidir = async (confirmar: boolean) => {
    setEnviando(true)
    setErro(null)
    try {
      await confirmarLogin(store, { entryId, geracao, confirmar, ...(revisao === undefined ? {} : { revisao }) })
      aoDecidir?.()
    } catch (e) {
      setErro(e)
    } finally {
      setEnviando(false)
    }
  }
  const nomes = bots.length ? listaDeNomes(bots, t('mercado.bot.e')) : t('mercado.login.seusBots')
  return (
    <div className="mercado-aviso alerta" role="alertdialog" aria-label={t('mercado.minhas.aConfirmar')}>
      <VStack gap={8}>
        <Text size="callout" as="div" dir="auto">{t('mercado.login.texto', { servico, bots: nomes })}</Text>
        {erro ? <Erro>{frasesDaRecusa(t, erro)}</Erro> : null}
        <HStack gap={8}>
          {enviando ? <Spinner /> : null}
          <Button disabled={enviando} onClick={() => void decidir(true)}>{t('mercado.login.confirmar')}</Button>
          <Button kind="secondary" disabled={enviando} onClick={() => void decidir(false)}>{t('mercado.login.desfazer')}</Button>
        </HStack>
      </VStack>
    </div>
  )
}
