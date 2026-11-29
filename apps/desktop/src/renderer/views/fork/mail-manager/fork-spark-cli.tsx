import { useEffect, useState } from 'react'
import { Button, CardSection } from '../../../components/Controls'
import { HStack } from '../../../components/Stack'
import { Text } from '../../../components/Text'
import { useT } from '../../../lib/fork-i18n/estado'
import { useModel } from '../../../lib/observable'
import { ltr } from '@shared/bidi'
import { EstadoSparkCli } from './fork-spark-estado'

export function SparkCliRow() {
  const [estado] = useState(() => new EstadoSparkCli())
  useModel(estado)
  useEffect(() => {
    const controller = new AbortController()
    void estado.ler(controller.signal)
    return () => controller.abort()
  }, [estado])

  return <SparkCliCard version={estado.version} opening={estado.opening} failed={estado.failed} open={() => estado.abrir()} />
}

export function SparkCliCard({ version, opening, failed, open }: {
  version: string | null; opening: boolean; failed: boolean; open: () => Promise<void>
}) {
  const t = useT()
  if (!version) return null
  return <CardSection title={t('mailManager.spark.titulo', { versao: ltr(version) })}>
    <HStack gap={12}>
      <Text tone="secondary" grow>{t('mailManager.spark.detalhe')}</Text>
      <Button kind="secondary" disabled={opening} onClick={() => void open()}>{t('mailManager.spark.atualizar')}</Button>
    </HStack>
    {failed ? <p className="mm-erro" role="alert">{t('mailManager.spark.falhou')}</p> : null}
  </CardSection>
}
