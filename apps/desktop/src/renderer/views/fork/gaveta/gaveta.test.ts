import { test } from 'node:test'
import assert from 'node:assert/strict'
import { normalizeBot, type Bot } from '../../../../shared/models.ts'
import { cliqueNoX, itensDaGaveta } from './gaveta.ts'

const bot = (extra: Record<string, unknown>): Bot => normalizeBot({ id: 'b1', ...extra } as Parameters<typeof normalizeBot>[0])

test('lista a resposta em curso e as terminadas das outras abas, sem repetir aba', () => {
  const b = bot({
    status: 'working', workingChat: 'b1', workingSession: 's1', startedAt: 50,
    recentReplies: [
      { chat: 'b1', session: 's2', outcome: 'failed', at: 40 },
      { chat: 'b1', session: 's1', outcome: 'done', at: 30 },
      { chat: 'b1', session: null, outcome: 'stopped', at: 20 },
      { chat: 'outra', session: 's9', outcome: 'done', at: 60 },
    ],
  })
  const itens = itensDaGaveta([b], 'b1', 's3', new Set())
  assert.deepEqual(itens.map((i) => [i.session, i.estado]), [['s1', 'working'], ['s2', 'failed'], [null, 'stopped']])
})

test('a aba aberta e as dispensadas ficam de fora', () => {
  const b = bot({ status: 'idle', recentReplies: [{ chat: 'b1', session: 's2', outcome: 'done', at: 40 }, { chat: 'b1', session: null, outcome: 'done', at: 10 }] })
  assert.deepEqual(itensDaGaveta([b], 'b1', null, new Set()).map((i) => i.session), ['s2'])
  const [item] = itensDaGaveta([b], 'b1', null, new Set())
  assert.deepEqual(itensDaGaveta([b], 'b1', null, new Set([item.chave])), [])
})

test('Hub antigo e resposta malformada não quebram a gaveta', () => {
  const b = bot({ status: 'idle', recentReplies: [{ chat: 'b1', outcome: 'talvez', at: 1 }, 'x'] })
  assert.deepEqual(b.recentReplies, [])
  assert.deepEqual(itensDaGaveta([bot({ status: 'idle' })], 'b1', null, new Set()), [])
})

test('bot sem estado não mostra resposta guardada', () => {
  assert.deepEqual(bot({ recentReplies: [{ chat: 'b1', session: 's2', outcome: 'done', at: 40 }] }).recentReplies, [])
})

test('o x só age no segundo clique seguido no mesmo item', () => {
  const primeiro = cliqueNoX(null, 'a')
  assert.deepEqual(primeiro, { armado: 'a', agir: false })
  assert.deepEqual(cliqueNoX(primeiro.armado, 'b'), { armado: 'b', agir: false }, 'clique em outro item rearma')
  assert.deepEqual(cliqueNoX(primeiro.armado, 'a'), { armado: null, agir: true })
})
