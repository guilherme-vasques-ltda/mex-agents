// Ajustes: movimento reduzido. A reorganização não cria animação própria; o que existe (a entrada da página, o hover da
// lista) usa os tokens que zeram com `prefers-reduced-motion`, e a rolagem suave entre seções respeita a mesma preferência.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const ler = (rel: string) => readFileSync(new URL(rel, import.meta.url), 'utf8')
const css = ler('../../settings/settings.css')
const novo = css.slice(css.indexOf('/* Ajustes:'))

test('o CSS novo de Ajustes (traço, chip, lista do celular) não declara transição nem animação', () => {
  assert.ok(novo.length > 200, 'achou o bloco novo')
  assert.doesNotMatch(novo, /\btransition\b|\banimation\b|@keyframes/)
})

test('os tokens de movimento que Ajustes usa zeram com movimento reduzido', () => {
  const tema = ler('../../../styles/theme.css')
  assert.match(tema, /prefers-reduced-motion: reduce\)\s*\{[^}]*--fade: 0s/s)
  assert.match(css, /animation: fade-in var\(--fade\)/)
  assert.match(css, /transition: background-color var\(--motion-hover\)/)
})

test('a rolagem entre seções de Avançado respeita o movimento reduzido', () => {
  const fonte = ler('../../settings/SettingsView.tsx')
  assert.match(fonte, /prefers-reduced-motion: reduce\)'\)\.matches \? 'auto' : 'smooth'/)
})
