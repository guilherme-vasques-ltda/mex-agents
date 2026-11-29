import { type CSSProperties } from 'react'
import { CardForm, CardSection, ChoicePicker, SegmentedChoice, Switch, ValueRow } from '../../components/Controls'
import { Text } from '../../components/Text'
import { ACCENTS, THEMES, appearancePrefs } from '../../lib/appearance'
import { DEFAULT_TEXT_SIZE, prefs, TEXT_SIZES, usePref } from '../../lib/prefs'
import { comAtalho, macDesteAparelho, webDesteAparelho } from '../../lib/atalhos'
import { APP_FONTS, fontStack } from '../../lib/appearance-choices'
import { useT, useIdioma, superficieIdioma } from '../../lib/fork-i18n/estado'
import './appearance.css'
import { semParametros } from './rotulo'
import { ProviderMascot } from '../usage/ProviderMascot'

// D165, fase A: Ajustes → Aparência (docs/reference/redesenho/components/AppearancePanel). Theme, accent,
// the text/sidebar preferences that were in Geral.

export function AppearanceSettings() {
  const t = useT()
  const tx = semParametros(t)
  const idioma = useIdioma()
  const [theme, setTheme] = usePref(appearancePrefs.theme)
  const [accent, setAccent] = usePref(appearancePrefs.accent)
  const [font, setFont] = usePref(appearancePrefs.font)
  const [textSize, setTextSize] = usePref(prefs.textSize)
  const [usageIconStyle, setUsageIconStyle] = usePref(prefs.usageIconStyle)
  const [compact, setCompact] = usePref(prefs.sidebarCompact)
  return (
    <div className="appearance-workspace idioma-superficie" {...superficieIdioma(idioma)}>
      <div className="appearance-visualization"><AppearancePreview /></div>
      <div className="appearance-controls" role="region" aria-label={t('ajustes.aparencia.controles')} tabIndex={0}>
        <CardForm>
          <CardSection title={t('ajustes.aparencia.tema')}>
            <ValueRow label={t('ajustes.aparencia.aparencia')}>
              <SegmentedChoice selection={theme} options={THEMES.map((x) => ({ id: x.id, label: tx(x.labelKey) }))} onChange={setTheme} />
            </ValueRow>
            <div className="appearance-row">
              <Text as="div" id="appearance-accent-label">{t('ajustes.aparencia.destaque')}</Text>
              <div className="appearance-swatches" role="radiogroup" aria-labelledby="appearance-accent-label">
                {ACCENTS.map((a) => (
                  <button
                    key={a.id}
                    role="radio"
                    aria-checked={a.id === accent}
                    aria-label={tx(a.labelKey)}
                    title={tx(a.labelKey)}
                    className="appearance-swatch"
                    style={{ '--c': `var(--accent-${a.id})` } as CSSProperties}
                    onClick={() => setAccent(a.id)}
                  />
                ))}
              </div>
            </div>
            {/* Barra04 (dono, 05/11/2026): cada fonte escrita nela mesma; padrão DM Sans, embutidas no app. */}
            <div className="appearance-row appearance-fonts-row">
              <Text as="div" id="appearance-font-label">{t('ajustes.aparencia.fonte')}</Text>
              <div className="appearance-fonts" role="radiogroup" aria-labelledby="appearance-font-label">
                {APP_FONTS.map((f) => (
                  <button key={f.id} role="radio" aria-checked={f.id === font} className="appearance-font"
                    style={{ fontFamily: fontStack(f.id) ?? 'var(--font-system)' }} onClick={() => setFont(f.id)}>
                    {'nameKey' in f ? t(f.nameKey) : f.name}
                  </button>
                ))}
              </div>
            </div>
          </CardSection>
          <CardSection title={t('ajustes.aparencia.textoEBarra')}>
            <ValueRow label={t('ajustes.aparencia.tamanhoTexto')}>
              <ChoicePicker restoreFocusOnClose language={superficieIdioma(idioma)}
                selection={textSize}
                options={TEXT_SIZES.map((s) => ({ id: s, label: s === DEFAULT_TEXT_SIZE ? t('ajustes.aparencia.ptPadrao', { tamanho: s }) : t('ajustes.aparencia.pt', { tamanho: s }) }))}
                onChange={setTextSize}
              />
            </ValueRow>
            <ValueRow label={t('ajustes.aparencia.iconesUso')}>
              <ChoicePicker restoreFocusOnClose language={superficieIdioma(idioma)} selection={usageIconStyle} options={[{ id: 'character', label: t('ajustes.aparencia.personagem') }, { id: 'original', label: t('ajustes.aparencia.original') }]} onChange={setUsageIconStyle} />
            </ValueRow>
            <Switch on={compact} onChange={setCompact}>
              {comAtalho(t('ajustes.aparencia.recolherBarra'), 'barraLateral', macDesteAparelho(), webDesteAparelho())}
            </Switch>
          </CardSection>
        </CardForm>
      </div>
    </div>
  )
}

/** D529b: prévia sem interação, nas mesmas preferências e tokens do app. */
function AppearancePreview() {
  const t = useT()
  const [compact] = usePref(prefs.sidebarCompact)
  const [usageIconStyle] = usePref(prefs.usageIconStyle)
  return (
    <div className={`appearance-preview${compact ? ' compact' : ''}`} aria-hidden>
      <div className="appearance-preview-sidebar">
        <span className="appearance-preview-line strong" />
        <span className="appearance-preview-line selected" />
        <span className="appearance-preview-line" />
        <span className="appearance-preview-line" />
        <div className="appearance-preview-usage">
          {['codex', 'claude'].map((id) => (
            <ProviderMascot key={id} provider={{ id, name: id, windows: [], source: '', updatedAt: 0 }} size={18} style={usageIconStyle} />
          ))}
        </div>
      </div>
      <div className="appearance-preview-chat">
        <div className="appearance-preview-bubble">{t('ajustes.aparencia.previaRecebida')}</div>
        <div className="appearance-preview-bubble mine">{t('ajustes.aparencia.previaEnviada')}</div>
        <div className="appearance-preview-composer">
          <span>{t('ajustes.aparencia.previaMensagem')}</span>
          <span className="appearance-preview-send" />
        </div>
      </div>
    </div>
  )
}
