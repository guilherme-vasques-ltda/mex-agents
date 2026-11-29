import { useEffect, useState } from 'react'
import { Button, CardSection } from '../../../components/Controls'
import { HStack } from '../../../components/Stack'
import { Text } from '../../../components/Text'
import { useT } from '../../../lib/fork-i18n/estado'
import { ltr } from '@shared/bidi'

export function SparkCliRow() {
  const [version, setVersion] = useState<string | null>(null)
  const [opening, setOpening] = useState(false)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    let active = true
    void window.codync.spark?.version().then(
      (found) => { if (active) setVersion(found) },
      () => { if (active) setVersion(null) },
    )
    return () => { active = false }
  }, [])
  async function open() {
    setOpening(true)
    setFailed(false)
    try {
      setFailed(!(await window.codync.spark?.openDesktop()))
    } catch {
      setFailed(true)
    } finally {
      setOpening(false)
    }
  }

  return <SparkCliCard version={version} opening={opening} failed={failed} open={open} />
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
