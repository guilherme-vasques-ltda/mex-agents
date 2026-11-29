import assert from 'node:assert/strict'
import test from 'node:test'
import type { BotStore } from './bot-store.ts'
import { saveBotSettingsIntent } from './fork-bot-settings-intents.ts'
import { ErroComChave } from '../views/fork/bot-settings/mensagem.ts'

const hub = (resposta: () => unknown) => {
  const calls: unknown[] = []
  const store = { ready: async () => ({ call: async (method: string, body: unknown) => { calls.push({ method, body }); return resposta() } }) } as unknown as BotStore
  return { calls, store }
}

test('ligar conta leva ao Hub a lista em que o gesto partiu', async () => {
  const { calls, store } = hub(() => ({}))
  await saveBotSettingsIntent(store, 'a', { connectors: ['outra', 'nova'], expectedConnectors: ['outra'] })
  assert.deepEqual(calls, [{ method: 'updateBot', body: { id: 'a', connectors: ['outra', 'nova'], expectedConnectors: ['outra'] } }])
})

test('lista vencida recusada pelo Hub vira a mensagem do catálogo; outro erro passa como veio', async () => {
  const vencida = hub(() => { throw new Error('connectors_stale: as contas do bot mudaram; releia antes de ligar outra.') })
  await assert.rejects(saveBotSettingsIntent(vencida.store, 'a', { connectors: ['notes'], expectedConnectors: [] }),
    (e: unknown) => e instanceof ErroComChave && e.chave === 'bots.ajustes.contasMudaram')
  const outro = hub(() => { throw new Error('unknown bot') })
  await assert.rejects(saveBotSettingsIntent(outro.store, 'a', { notify: true }), (e: unknown) => !(e instanceof ErroComChave) && (e as Error).message === 'unknown bot')
})
