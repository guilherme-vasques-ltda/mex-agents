import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'
import ts from 'typescript'
import * as legibility from './legibility.ts'
import * as sidebarLayout from './sidebar-layout.ts'
import { ptBR } from './fork-i18n/pt-BR.ts'
import { CATALOGOS } from './fork-i18n/index.ts'
import * as appearanceChoices from './appearance-choices.ts'

const designTokensFile = readFileSync(new URL('../../../../../apps/desktop/design/tokens.json', import.meta.url))
const designTokens = JSON.parse(designTokensFile.toString()).color.tokens as { name: string; value: Record<string, string> }[]
const tokenValue = (name: string, dark: boolean) => designTokens.find((t) => t.name === name)?.value[dark ? 'dark' : 'light']!
const tokenRGB = (name: string, dark: boolean): legibility.RGB => {
  const value = tokenValue(name, dark)
  return (value.startsWith('#') ? [1, 3, 5].map((i) => parseInt(value.slice(i, i + 2), 16)) : value.match(/[\d.]+/g)!.slice(0, 3).map(Number)) as unknown as legibility.RGB
}

const css = (file: string) => readFileSync(new URL(file, import.meta.url), 'utf8')
// D165 F5-R2/F6: execute the real appearance/prefs modules with synthetic browser boundaries.
// Native decode/IndexedDB and the actual React controls are also exercised by the PR's browser probes.
function fixture(initial: Record<string, string> = {}, opts: { realTokens?: boolean; pixels?: boolean; reduceTransparency?: boolean; moreContrast?: boolean; listaTokens?: boolean } = {}) {
  let leiturasDeEstilo = 0
  const react = { useSyncExternalStore: (_subscribe: unknown, get: () => unknown) => get() }
  const imageStore = new Map<string, Blob>()
  let decodedHeic = false
  let releaseDecode = () => {}
  let enteredDecode = () => {}
  const entered = new Promise<void>((resolve) => { enteredDecode = resolve })
  const gate = new Promise<void>((resolve) => { releaseDecode = resolve })
  const storage = new Map<string, string>(Object.entries(initial))
  const windowEvents = new Map<string, ((event: unknown) => void)[]>()
  // The variables apply() writes on <html>, for the Transparência por área case (D169).
  const vars = new Map<string, string>()
  const style = { setProperty: (name: string, value: string) => { vars.set(name, value) }, removeProperty: (name: string) => { vars.delete(name) } }
  const context = {
    Blob, console,
    window: { addEventListener(name: string, listener: (event: unknown) => void) { windowEvents.set(name, [...(windowEvents.get(name) ?? []), listener]) }, matchMedia: (query: string) => ({ matches: query.includes('reduced-transparency') ? !!opts.reduceTransparency : query.includes('contrast') ? !!opts.moreContrast : false, addEventListener() {} }) },
    localStorage: { getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => storage.set(k, v) },
    getComputedStyle: (el: { dataset: { theme?: string } }) => {
      leiturasDeEstilo++
      const getPropertyValue = (name: string) => opts.realTokens ? tokenValue(name.slice(2), el.dataset.theme === 'dark') ?? '' : '#fbfaf7'
      // Como no Chromium, o estilo computado lista as variáveis (MX-93: o retrato de cada tema).
      return opts.listaTokens ? Object.assign(designTokens.map((t) => `--${t.name}`), { getPropertyValue }) : { getPropertyValue }
    },
    URL: { createObjectURL: () => `blob:synthetic-${++urlId}`, revokeObjectURL() {} },
    Image: class {
      src = ''
      naturalWidth = 1920
      naturalHeight = 1200
      async decode() { if (!opts.pixels) throw new Error('Sem pixels nesta fixture') }
    },
    createImageBitmap: async (file: File) => {
      if (file.name === 'pending.png') { enteredDecode(); await gate }
      if (file.name === 'invalid.png') throw new Error('The source image could not be decoded.')
      if (/\.heic$/.test(file.name)) { decodedHeic = true; throw new Error('The source image could not be decoded.') }
      return { width: 64, height: 64, file, close() {} }
    },
    document: {
      documentElement: { dataset: {}, style, append() {} }, addEventListener() {},
      createElement() { return { dataset: {}, setAttribute() {} } },
    },
    indexedDB: {
      open() {
        const open: any = {}
        // Opening is asynchronous, as in IDB; Remover→invalid is dispatched before this returns.
        setImmediate(() => {
          open.result = {
            close() {},
            transaction(_name: string, mode: string) {
              const ops: (() => void)[] = []
              const tx: any = { objectStore: () => ({
                put: (blob: Blob, key: string) => { ops.push(() => imageStore.set(key, blob)) },
                delete: (key: string) => { ops.push(() => imageStore.delete(key)) },
                get: (key: string) => {
                  const req: any = {}
                  setImmediate(() => { req.result = imageStore.get(key); req.onsuccess() })
                  return req
                },
              }) }
              if (mode === 'readwrite') setImmediate(() => { ops.forEach((op) => op()); tx.oncomplete() })
              return tx
            },
          }
          open.onsuccess()
        })
        return open
      },
    },
  }
  let urlId = 0
  function load(file: string, dependencies: Record<string, unknown>) {
    const exports: any = {}
    const source = readFileSync(new URL(file, import.meta.url), 'utf8')
    const code = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 } }).outputText
    runInNewContext(code, { ...context, exports, require: (id: string) => {
      // PR g: os fundos em JPEG ou WebP; o módulo recebe a URL do arquivo.
      if (id.endsWith('.jpg') || id.endsWith('.webp')) return id
      assert.ok(id in dependencies, `dependência declarada: ${id}`)
      return dependencies[id]
    } })
    return exports
  }
  const prefs = load('./prefs.ts', { react, './sidebar-layout': sidebarLayout })
  const a = load('./appearance.ts', { react, './prefs': prefs, './legibility': legibility, './appearance-choices': appearanceChoices, './fork-i18n/pt-BR.ts': { ptBR } }) as typeof import('./appearance')
  a.startAppearance()
  const image = (name = 'valid.png') => new File([name], name, { type: 'image/png' })
  const settle = async () => { for (let i = 0; i < 12; i++) await new Promise<void>((r) => setImmediate(r)) }
  return { a, image, entered, releaseDecode, settle, dataset: context.document.documentElement.dataset as Record<string, string>, storageEvent: (event: unknown) => windowEvents.get('storage')?.forEach(fn => fn(event)), stored: () => imageStore.get('custom') ?? null, vars, storage, decodedHeic: () => decodedHeic, leiturasDeEstilo: () => leiturasDeEstilo }
}

test('MX-93: os tokens de cada tema são lidos numa leitura de estilo só, e com os mesmos valores', () => {
  for (const dark of [false, true]) {
    const lista = fixture({ appearanceTheme: JSON.stringify(dark ? 'dark' : 'light') }, { realTokens: true, listaTokens: true })
    const direta = fixture({ appearanceTheme: JSON.stringify(dark ? 'dark' : 'light') }, { realTokens: true })
    lista.a.apply(); lista.a.apply()
    direta.a.apply(); direta.a.apply()
    assert.equal(lista.leiturasDeEstilo(), 1)
    assert.ok(direta.leiturasDeEstilo() > 3, 'sem a lista, cai na leitura direta por token')
    assert.deepEqual([...lista.vars], [...direta.vars])
  }
})

// D529: só a ausência de escolha usa Mexerica; abrir não grava appearanceAccent.
test('D529: sem escolha salva o destaque é Mexerica nos dois temas, sem gravar preferência', () => {
  for (const dark of [false, true]) {
    const f = fixture({ appearanceTheme: JSON.stringify(dark ? 'dark' : 'light'), appearanceWallpaper: '"none"' }, { realTokens: true })
    assert.equal(f.a.DEFAULT_ACCENT, 'mexerica')
    assert.equal(f.a.appearancePrefs.accent.get(), 'mexerica')
    assert.equal(f.storage.has('appearanceAccent'), false)
    const actual = f.vars.get('--legible-accent')!.match(/[\d.]+/g)!.map(Number) as unknown as legibility.RGB
    assert.deepEqual(actual, legibility.readableForeground(tokenRGB('accent-mexerica', dark), tokenRGB('ink-2', dark), dark))
  }
})

test('D529: escolhas salvas, inclusive Verde e Violeta, prevalecem sobre o novo padrão nos dois temas', () => {
  for (const dark of [false, true]) for (const id of ['mexerica', 'folha', 'verde', 'violeta', 'jade', 'azul', 'ambar', 'rosa', 'grafite'] as const) {
    const raw = JSON.stringify(id)
    const f = fixture({ appearanceAccent: raw, appearanceTheme: JSON.stringify(dark ? 'dark' : 'light') })
    assert.equal(f.a.appearancePrefs.accent.get(), id)
    assert.equal(f.storage.get('appearanceAccent'), raw)
  }
})

test('D529: cor salva desconhecida ou corrompida usa o padrão nos dois temas sem regravar a preferência', () => {
  for (const dark of [false, true]) for (const raw of ['"desconhecida"', '""', '" verde "', 'null', '42', 'true', '[]', '{}', '', '{', 'verde']) {
    const f = fixture({ appearanceAccent: raw, appearanceTheme: JSON.stringify(dark ? 'dark' : 'light'), appearanceWallpaper: '"none"' }, { realTokens: true })
    assert.equal(f.a.appearancePrefs.accent.get(), f.a.DEFAULT_ACCENT, raw)
    assert.equal(f.storage.get('appearanceAccent'), raw, 'não regrava a preferência inválida ao abrir')
    const actual = f.vars.get('--legible-accent')!.match(/[\d.]+/g)!.map(Number) as unknown as legibility.RGB
    assert.deepEqual(actual, legibility.readableForeground(tokenRGB(`accent-${f.a.DEFAULT_ACCENT}`, dark), tokenRGB('ink-2', dark), dark), raw)
  }
})

test('D346: Verde tem token nos dois temas e passa o contraste dos outros destaques', () => {
  const lum = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4).reduce((sum, c, i) => sum + c * [0.2126, 0.7152, 0.0722][i]!, 0)
  const ratio = (a: string, b: string) => { const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m); return (x! + 0.05) / (y! + 0.05) }
  for (const dark of [false, true]) {
    const verde = tokenValue('accent-verde', dark)
    assert.equal(verde, dark ? '#2dd4bf' : '#0c706e')
    assert.ok(ratio(tokenValue('on-accent', dark), verde) >= 5.3, 'texto sobre o botão')
    assert.ok(ratio(verde, tokenValue('canvas', dark)) >= 4.5, 'destaque sobre o fundo')
    assert.ok(ratio(verde, tokenValue('surface', dark)) >= 4.5, 'destaque sobre o cartão')
  }
})

test('D529: Mexerica e Folha abrem a lista, têm tradução e persistem nos dois temas', async () => {
  const { a } = fixture()
  assert.deepEqual(Array.from(a.ACCENTS, (x) => x.id), ['mexerica', 'folha', 'verde', 'violeta', 'azul', 'jade', 'ambar', 'rosa', 'grafite', 'laranja-claro', 'verde-claro'])
  for (const choice of a.ACCENTS) {
    assert.equal(choice.label, ptBR[choice.labelKey])
    for (const catalog of Object.values(CATALOGOS)) assert.ok(catalog[choice.labelKey]?.trim(), choice.labelKey)
    if (choice.id !== 'mexerica' && choice.id !== 'folha') continue
    for (const dark of [false, true]) {
      const color = tokenRGB(`accent-${choice.id}`, dark)
      assert.ok(legibility.contrast(tokenRGB('on-accent', dark), color) >= 5.3, `${choice.id}: texto sobre botão`)
      for (const ground of ['canvas', 'surface']) assert.ok(legibility.contrast(color, tokenRGB(ground, dark)) >= 4.5, `${choice.id}: ${ground}`)
    }
  }
  for (const id of ['mexerica', 'folha'] as const) for (const dark of [false, true]) {
    const f = fixture({ appearanceTheme: JSON.stringify(dark ? 'dark' : 'light'), appearanceWallpaper: '"none"' }, { realTokens: true })
    f.a.appearancePrefs.accent.set(id)
    await f.settle()
    assert.equal(f.storage.get('appearanceAccent'), JSON.stringify(id))
    const restored = fixture(Object.fromEntries(f.storage), { realTokens: true })
    assert.equal(restored.a.appearancePrefs.accent.get(), id)
    assert.match(css('../styles/theme.css'), new RegExp(`\\[data-accent="${id}"\\] \\{ --accent: var\\(--accent-${id}\\); \\}`))
    const foreground = restored.vars.get('--legible-accent')!.match(/[\d.]+/g)!.map(Number) as unknown as legibility.RGB
    for (const ground of ['canvas', 'surface']) assert.ok(legibility.contrast(foreground, tokenRGB(ground, dark)) >= 4.5, `${id}: texto ajustado em ${ground}`)
  }
})

test('destaques claros: mais luminosos que as referências, contraste e persistência nos dois temas', async () => {
  for (const [id, base] of [['laranja-claro', 'mexerica'], ['verde-claro', 'verde']] as const) {
    for (const dark of [false, true]) {
      const color = tokenRGB(`accent-${id}`, dark)
      assert.ok(legibility.luminance(color) > legibility.luminance(tokenRGB(`accent-${base}`, dark)), `${id}: mais claro no mesmo tema`)
      assert.ok(legibility.contrast(tokenRGB('on-accent', dark), color) >= 5.1, `${id}: tinta sobre o preenchimento`)
      for (const ground of ['canvas', 'surface']) assert.ok(legibility.contrast(color, tokenRGB(ground, dark)) >= 4.5, `${id}: ${ground}`)
      const f = fixture({ appearanceTheme: JSON.stringify(dark ? 'dark' : 'light'), appearanceWallpaper: '"none"' }, { realTokens: true })
      f.a.appearancePrefs.accent.set(id)
      await f.settle()
      assert.equal(f.dataset.accent, id)
      assert.equal(f.storage.get('appearanceAccent'), JSON.stringify(id))
      const restored = fixture(Object.fromEntries(f.storage), { realTokens: true })
      assert.equal(restored.a.appearancePrefs.accent.get(), id)
      assert.equal(restored.storage.get('appearanceAccent'), JSON.stringify(id))
      assert.match(css('../styles/theme.css'), new RegExp(`\\[data-accent="${id}"\\] \\{ --accent: var\\(--accent-${id}\\); \\}`))
    }
  }
})

test('fonte: Sistema por padrão, Sistema volta à pilha dos tokens; etiquetas grafite e valor inválido seguro', () => {
  const f = fixture()
  assert.equal(f.a.appearancePrefs.font.get(), 'sistema')
  assert.equal(f.vars.has('--font-sans'), false)
  f.a.appearancePrefs.font.set('dmsans')
  assert.equal(f.vars.get('--font-sans'), "'DM Sans', var(--font-system)")
  f.a.appearancePrefs.font.set('plex')
  assert.equal(f.vars.get('--font-sans'), "'IBM Plex Sans', var(--font-system)")
  f.a.appearancePrefs.font.set('sistema')
  assert.equal(f.vars.has('--font-sans'), false)
  assert.equal(f.vars.get('--tag-l1-bg'), 'var(--tag-grafite-bg)')
  assert.equal(f.vars.get('--tag-l0-ink'), 'var(--tag-grafite-ink)')
  f.a.appearancePrefs.sidebarTagColors.set({ l1: 'azul', l2: 'roxo', l3: 'ambar' })
  assert.equal(f.vars.get('--tag-l1-ink'), 'var(--tag-azul-ink)')
  assert.equal(f.vars.get('--tag-l2-bg'), 'var(--tag-grafite-bg)')
  assert.equal(f.vars.get('--tag-l3-bg'), 'var(--tag-ambar-bg)')
  const saved = fixture({ appearanceFont: '"comic"' })
  assert.equal(saved.a.appearancePrefs.font.get(), 'sistema')
})

test('Toques Mexerica saiu: a preferência gravada é ignorada e a janela não ganha marca nem hover próprio', () => {
  for (const raw of [undefined, 'true', 'false']) {
    const f = fixture(raw === undefined ? {} : { appearanceMexericaTouches: raw })
    assert.equal('mexericaTouches' in f.a.appearancePrefs, false)
    assert.equal(f.dataset.toquesMexerica, undefined)
    assert.equal(f.vars.has('--mx-hover-fill'), false)
    assert.equal(f.vars.has('--mx-hover-ink'), false)
    assert.equal(f.storage.get('appearanceMexericaTouches'), raw)
  }
})
