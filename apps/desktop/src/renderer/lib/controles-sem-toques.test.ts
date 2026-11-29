import assert from 'node:assert/strict'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import React from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { createServer } from 'vite'

/** DOM real dos controles: nem a preferência antiga dos Toques Mexerica, gravada como ligada, acrescenta desenho. */
test('carregando e progresso desenham só o controle de base, mesmo com os Toques gravados como ligados', async () => {
  const storage = new Map([['appLanguage', '"pt-BR"'], ['appearanceMexericaTouches', 'true']])
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: (key: string) => storage.get(key) ?? null,
    setItem: (key: string, value: string) => storage.set(key, value),
  } })
  Object.defineProperty(globalThis, 'window', { configurable: true, value: {
    codync: { platform: 'linux' }, addEventListener() {}, removeEventListener() {},
    matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }),
  } })
  const vite = await createServer({ configFile: false,
    root: fileURLToPath(new URL('../../../', import.meta.url)),
    server: { middlewareMode: true }, resolve: { alias: { '@shared': fileURLToPath(new URL('../../shared', import.meta.url)) } },
  })
  try {
    const { Spinner, ProgressBar } = await vite.ssrLoadModule('/src/renderer/components/Controls.tsx')
    const render = (component: React.ComponentType<any>, props: object) => renderToStaticMarkup(React.createElement(component, props))
    const spinner = render(Spinner, { size: 14 })
    assert.match(spinner, /^<svg class="spinner" width="14" height="14" viewBox="0 0 14 14" aria-label="Carregando" role="img"><circle /)
    assert.equal((spinner.match(/<svg/g) ?? []).length, 1)
    assert.doesNotMatch(spinner, /<span|mx-|aria-hidden/)
    assert.equal(render(ProgressBar, { value: .37, label: '37% used', fill: 'var(--accent)', className: 'usage-bar' }),
      '<div class="progress-track usage-bar" role="progressbar" aria-label="37% used" aria-valuemin="0" aria-valuemax="100" aria-valuenow="37"><div class="progress-fill" style="transform:scaleX(0.37);background:var(--accent)"></div></div>')
  } finally {
    await vite.close()
  }
})
