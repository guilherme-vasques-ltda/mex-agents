// ajustes-tela-01: a tela de Ajustes, no lugar da barra lateral e
// da conversa, como Rotinas (mesma camada, cabeçalho e placa: rotinas-central/routines-central.css). A janela
// fica montada e inerte por baixo (WithRoutinesScreen): rascunhos, editor do bot, space e chamada continuam.
import { superficieIdioma, useIdioma, useT } from '../../../lib/fork-i18n/estado'
import { useEffect, useRef, useSyncExternalStore } from 'react'
import { Icon } from '../../../components/Icon'
import { useEscape } from '../../../components/Overlay'
import { useModel } from '../../../lib/observable'
import { SettingsView } from '../../settings/SettingsView'
import { settingsScreen } from './lugar-atual'
import { voltarDosAjustes } from './tela'
import './ajustes-tela.css'

export { settingsScreen }

/** O celular e as janelas estreitas (a mesma largura do CSS de Ajustes): a lista de grupos e a página são telas separadas. */
const ESTREITA = '(max-width: 640px)'
const assinarLargura = (aviso: () => void) => { const c = window.matchMedia(ESTREITA); c.addEventListener('change', aviso); return () => c.removeEventListener('change', aviso) }
const useEstreita = () => useSyncExternalStore(assinarLargura, () => window.matchMedia(ESTREITA).matches, () => false)

export function AjustesTela() {
  const t = useT()
  const idioma = useIdioma()
  const tela = useModel(settingsScreen)
  const back = useRef<HTMLButtonElement>(null)
  const estreita = useEstreita()
  // Como em Rotinas, o foco vai para Voltar ao abrir.
  useEffect(() => back.current?.focus({ preventScroll: true }), [])
  // Uma folha ou diálogo aberto dentro dos Ajustes entra depois na pilha e fecha antes; só então Esc volta.
  useEscape(tela.open, () => voltarDosAjustes(tela, estreita), back)
  if (!tela.grupo) return null
  return (
    <div className="rc-page aj-page" role="region" aria-label={t('ajustes.tela')}>
      <header className="rc-header drag idioma-superficie" {...superficieIdioma(idioma)}>
        <button ref={back} className="rc-back no-drag" aria-label={t('ajustes.voltar')} title={t('ajustes.voltarDica')} onClick={() => voltarDosAjustes(tela, estreita)}>
          <Icon name="arrow.left" size={14} weight="medium" />
        </button>
        <h1 className="rc-title">{t('ajustes.tela')}</h1>
      </header>
      <SettingsView grupo={tela.grupo} aba={tela.aba} sub={tela.sub} lista={tela.lista} onGrupo={(grupo) => tela.setGrupo(grupo)} onAba={(aba) => tela.setAba(aba)} onSub={(sub) => tela.setSub(sub)} onIr={(page, aba) => tela.ir(page, aba)} />
    </div>
  )
}
