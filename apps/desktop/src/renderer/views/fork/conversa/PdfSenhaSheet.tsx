import { useEffect, useState } from 'react'
import { Button, Spinner } from '../../../components/Controls'
import { ModalHeader, Sheet, SheetPage } from '../../../components/Overlay'
import { HStack, VStack } from '../../../components/Stack'
import { Text } from '../../../components/Text'
import { superficieIdioma, useIdioma, useT } from '../../../lib/fork-i18n/estado'
import { useModel } from '../../../lib/observable'
import { pdfSenha, type ResultadoSenha } from '../../../store/fork-pdf-senha'

export function PdfSenhaSheet() {
  const t = useT()
  const idioma = useIdioma()
  const pedido = useModel(pdfSenha).atual
  const [senha, setSenha] = useState('')
  const [estado, setEstado] = useState<ResultadoSenha | 'ocupado' | null>(null)
  useEffect(() => {
    setSenha('')
    setEstado(null)
  }, [pedido?.id])
  const abrir = async () => {
    const valor = senha
    setSenha('')
    setEstado('ocupado')
    setEstado(await pdfSenha.enviar(valor))
  }
  const erro = estado === 'errada' ? t('conversa.pdfSenha.errada') : estado === 'limite' ? t('conversa.pdfSenha.limite') : estado === 'falhou' ? t('conversa.pdfSenha.falhou') : null
  return (
    <Sheet language={superficieIdioma(idioma)} open={pedido !== null} onClose={() => { pdfSenha.pular() }} width={440}>
      {pedido ? <SheetPage>
        <ModalHeader closeTitle={t('conversa.pdfSenha.semSenha')} title={t('conversa.pdfSenha.titulo')} subtitle={pedido.nome} />
        <VStack gap={10} style={{ padding: '4px 20px 20px' }}>
          <Text size="callout">{t('conversa.pdfSenha.texto')}</Text>
          <Text size="caption" tone="secondary">{t('conversa.pdfSenha.aviso')}</Text>
          <input className="field-box" type="password" autoComplete="off" autoCorrect="off" autoCapitalize="off" spellCheck={false} autoFocus
            aria-label={t('conversa.pdfSenha.campo')} aria-invalid={erro !== null} maxLength={256} value={senha} disabled={estado === 'ocupado'}
            onChange={(e) => setSenha(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter' && senha) void abrir() }} />
          {erro ? <Text size="caption" tone="danger" role="alert">{erro}</Text> : null}
          <HStack gap={8} justify="flex-end">
            {estado === 'ocupado' ? <Spinner /> : null}
            <Button kind="secondary" onClick={() => { pdfSenha.pular() }} disabled={estado === 'ocupado'}>{t('conversa.pdfSenha.semSenha')}</Button>
            <Button onClick={() => void abrir()} disabled={estado === 'ocupado' || !senha}>{t('conversa.pdfSenha.abrir')}</Button>
          </HStack>
        </VStack>
      </SheetPage> : null}
    </Sheet>
  )
}
