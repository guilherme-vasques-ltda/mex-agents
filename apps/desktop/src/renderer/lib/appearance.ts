import { useSyncExternalStore } from 'react'
import { pref } from './prefs'
import { legibleOn, over, readableForeground, type RGB } from './legibility'
import { ptBR } from './fork-i18n/pt-BR.ts'
import type { ChaveTexto } from './fork-i18n/index.ts'
import { DEFAULT_APP_FONT, DEFAULT_TAG_COLORS, fontStack, isAppFont, readTagColors, tagColorVars, type AppFont } from './appearance-choices'

// Ajustes → Aparência: o tema, a cor de destaque, a fonte e as variáveis que eles escrevem no <html>.
// Local a este Mac (sem campo no Hub). O fundo da janela é sólido e neutro, sem imagem nem transparência.

export type ThemeChoice = 'system' | 'light' | 'dark'
export type AccentChoice = 'mexerica' | 'folha' | 'verde' | 'violeta' | 'azul' | 'jade' | 'ambar' | 'rosa' | 'grafite' | 'laranja-claro' | 'verde-claro'
/** D529: Mexerica só para quem nunca escolheu. Uma escolha salva (inclusive Verde) continua valendo. */
export const DEFAULT_ACCENT: AccentChoice = 'mexerica'

export const THEMES: { id: ThemeChoice; label: string; labelKey: ChaveTexto }[] = [
  { id: 'system', label: ptBR['ajustes.tema.sistema'], labelKey: 'ajustes.tema.sistema' },
  { id: 'light', label: ptBR['ajustes.tema.claro'], labelKey: 'ajustes.tema.claro' },
  { id: 'dark', label: ptBR['ajustes.tema.escuro'], labelKey: 'ajustes.tema.escuro' },
]

export const ACCENTS: { id: AccentChoice; label: string; labelKey: ChaveTexto }[] = [
  { id: 'mexerica', label: ptBR['ajustes.cor.mexerica'], labelKey: 'ajustes.cor.mexerica' },
  { id: 'folha', label: ptBR['ajustes.cor.folha'], labelKey: 'ajustes.cor.folha' },
  { id: 'verde', label: ptBR['ajustes.cor.verde'], labelKey: 'ajustes.cor.verde' },
  { id: 'violeta', label: ptBR['ajustes.cor.violeta'], labelKey: 'ajustes.cor.violeta' },
  { id: 'azul', label: ptBR['ajustes.cor.azul'], labelKey: 'ajustes.cor.azul' },
  { id: 'jade', label: ptBR['ajustes.cor.jade'], labelKey: 'ajustes.cor.jade' },
  { id: 'ambar', label: ptBR['ajustes.cor.ambar'], labelKey: 'ajustes.cor.ambar' },
  { id: 'rosa', label: ptBR['ajustes.cor.rosa'], labelKey: 'ajustes.cor.rosa' },
  { id: 'grafite', label: ptBR['ajustes.cor.grafite'], labelKey: 'ajustes.cor.grafite' },
  { id: 'laranja-claro', label: ptBR['ajustes.cor.laranjaClaro'], labelKey: 'ajustes.cor.laranjaClaro' },
  { id: 'verde-claro', label: ptBR['ajustes.cor.verdeClaro'], labelKey: 'ajustes.cor.verdeClaro' },
]

export const appearancePrefs = {
  theme: pref<ThemeChoice>('appearanceTheme', 'system'),
  accent: pref<AccentChoice>('appearanceAccent', DEFAULT_ACCENT, (value): value is AccentChoice => typeof value === 'string' && ACCENTS.some((a) => a.id === value)),
  /** Barra04: Ajustes → Aparência → Fonte (lib/appearance-choices.ts). */
  font: pref<AppFont>('appearanceFont', DEFAULT_APP_FONT, isAppFont),
  /** Barra04: Ajustes → Barra lateral → Cores das etiquetas, por nível; padrão Grafite. Lido com `readTagColors`. */
  sidebarTagColors: pref<unknown>('sidebarTagColors', DEFAULT_TAG_COLORS),
}

const systemDark = window.matchMedia('(prefers-color-scheme: dark)')

export const isSystemDark = () => systemDark.matches

/** The theme in use: the choice, or the system's when the choice is Sistema. */
export function resolvedDark() {
  const theme = appearancePrefs.theme.get()
  return theme === 'system' ? systemDark.matches : theme === 'dark'
}

export interface AppearanceState {
  dark: boolean
}

let state: AppearanceState = { dark: false }
const listeners = new Set<() => void>()
function setState(next: AppearanceState) {
  state = next
  for (const l of listeners) l()
}
const subscribe = (l: () => void) => {
  listeners.add(l)
  return () => void listeners.delete(l)
}

export function useAppearance() {
  return useSyncExternalStore(subscribe, () => state)
}

/** Re-renders with the resolved theme (Sistema follows the Mac). */
export function useResolvedDark() {
  return useAppearance().dark
}

// --- Token values read back from tokens.css. ---

/**
 * A token's value as tokens.css declares it for a theme, read from a hidden probe that carries its own
 * `data-theme`: the probe re-declares every token, so the values written on <html> don't leak into it.
 */
function tokenColor(name: string, dark: boolean): [number, number, number, number] {
  const raw = tokenValue(name, dark)
  const hex = /^#([0-9a-f]{6})$/i.exec(raw)
  if (hex) {
    const n = parseInt(hex[1]!, 16)
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255, 1]
  }
  const m = /rgba?\(([^)]+)\)/.exec(raw)
  const parts = m ? m[1]!.split(',').map((p) => Number(p.trim())) : [0, 0, 0, 1]
  return [parts[0] ?? 0, parts[1] ?? 0, parts[2] ?? 0, parts[3] ?? 1]
}
const probes: { light?: HTMLElement; dark?: HTMLElement } = {}
/**
 * MX-93: tokens.css é estático, então cada tema é lido uma vez, num retrato de todas as variáveis da sonda. Ler a
 * sonda a cada token, entre as escritas que apply() faz no <html>, forçava recalcular o estilo do documento inteiro
 * (34 vezes no arranque; com a abertura na tela, isso atrasava o app). Nome fora do retrato: leitura direta.
 */
const tokenValues: { light?: Map<string, string>; dark?: Map<string, string> } = {}
function tokenValue(name: string, dark: boolean): string {
  const theme = dark ? 'dark' : 'light'
  const probe = probes[theme] ??= (() => {
    const el = document.createElement('div')
    el.dataset.theme = theme
    el.hidden = true
    el.setAttribute('aria-hidden', 'true')
    document.documentElement.append(el)
    return el
  })()
  const values = tokenValues[theme] ??= (() => {
    const style = getComputedStyle(probe)
    const all = new Map<string, string>()
    for (let i = 0; i < (style.length ?? 0); i++) {
      const property = style[i]
      if (property?.startsWith('--')) all.set(property.slice(2), style.getPropertyValue(property).trim())
    }
    return all
  })()
  let value = values.get(name)
  if (value === undefined) {
    value = getComputedStyle(probe).getPropertyValue(`--${name}`).trim()
    if (value) values.set(name, value)
  }
  return value
}
const rgb = (c: readonly number[]): RGB => [c[0]!, c[1]!, c[2]!]

export function apply() {
  const root = document.documentElement
  const dark = resolvedDark()
  root.dataset.theme = dark ? 'dark' : 'light'
  root.dataset.accent = appearancePrefs.accent.get()
  const font = fontStack(appearancePrefs.font.get())
  if (font) root.style.setProperty('--font-sans', font)
  else root.style.removeProperty('--font-sans')
  for (const [name, value] of tagColorVars(readTagColors(appearancePrefs.sidebarTagColors.get()))) root.style.setProperty(name, value)

  const style = root.style
  for (const name of ['accent', 'attention', 'danger', 'success'] as const) {
    const source = name === 'accent' ? `accent-${appearancePrefs.accent.get()}` : name
    const color = readableForeground(rgb(tokenColor(source, dark)), rgb(tokenColor('ink-2', dark)), dark)
    style.setProperty(`--legible-${name}`, `rgb(${color.join(', ')})`)
  }
  // O cartão do Donna empilha selected (8%/10%) e field (5%/7%) sobre a barra lateral.
  const ink = rgb(tokenColor('ink', dark))
  const selected = tokenColor('selected', dark)[3]
  const field = tokenColor('field', dark)[3]
  const ground = over(ink, 1 - (1 - selected) * (1 - field), rgb(tokenColor('surface', dark)))
  for (const name of ['secondary', 'accent', 'attention', 'danger', 'success'] as const) {
    const source = name === 'secondary' ? 'ink-2' : name === 'accent' ? `accent-${appearancePrefs.accent.get()}` : name
    let color: RGB
    try {
      color = legibleOn(rgb(tokenColor(source, dark)), [ground], dark, 4.5)
    } catch {
      color = dark ? [255, 255, 255] : [0, 0, 0]
    }
    style.setProperty(`--donna-text-${name}`, `rgb(${color.join(', ')})`)
  }
  for (const p of ['--ink-2', '--ink-3', '--accent-marca']) style.removeProperty(p)
  setState({ dark })
}

let started = false

/** Applies the appearance now and keeps it current: preferences (this window or another) and the system's theme. */
export function startAppearance() {
  apply()
  if (started) return
  started = true
  for (const p of Object.values(appearancePrefs)) p.subscribe(apply)
  systemDark.addEventListener('change', apply)
  // A missed change while the window was hidden never outlives the next look at it (lib/theme.ts).
  document.addEventListener('visibilitychange', apply)
  window.addEventListener('focus', apply)
}
