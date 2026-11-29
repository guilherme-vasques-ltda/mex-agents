// Biblioteca de ícones da Mexerica (brand/assets/icon/mexerica): fica no repositório sem uso no app, e o pacote
// continua batendo com HASHES.tsv e o manifesto.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const pasta = fileURLToPath(new URL('../../../../../brand/assets/icon/mexerica/', import.meta.url))
const renderer = fileURLToPath(new URL('..', import.meta.url))
const manifesto = JSON.parse(readFileSync(join(pasta, 'manifesto.json'), 'utf8')) as { total: number; icones: { id: string; arquivo: string }[] }

test('o pacote em brand/ bate com o HASHES.tsv e o manifesto', () => {
  const linhas = readFileSync(join(pasta, 'HASHES.tsv'), 'utf8').trim().split('\n').slice(1).map((l) => l.split('\t'))
  for (const [caminho, sha, bytes] of linhas) {
    const dados = readFileSync(join(pasta, caminho))
    assert.equal(createHash('sha256').update(dados).digest('hex'), sha, caminho)
    assert.equal(dados.length, Number(bytes), caminho)
  }
  const listados = new Set(linhas.map(([caminho]) => caminho))
  assert.equal(manifesto.icones.length, manifesto.total)
  assert.equal(new Set(manifesto.icones.map((i) => i.id)).size, manifesto.total)
  for (const i of manifesto.icones) assert.ok(listados.has(i.arquivo), i.arquivo)
  assert.deepEqual(readdirSync(join(pasta, 'svg')).map((f) => `svg/${f}`).sort(), manifesto.icones.map((i) => i.arquivo).sort())
})

test('o app desenha os ícones de antes: nenhuma tela pede um ícone mx- da biblioteca', () => {
  const icon = readFileSync(join(renderer, 'components/Icon.tsx'), 'utf8')
  assert.doesNotMatch(icon, /iconeMexerica|fork-icones-mexerica/)
  const composer = readFileSync(join(renderer, 'views/thread/Composer.tsx'), 'utf8')
  assert.match(composer, /send: \['arrow\.up', t\('conversa\.compositor\.enviar'\)\]/)
  assert.doesNotMatch(composer, /<Icon name="mx-/)
})
