import { test } from 'node:test'
import assert from 'node:assert/strict'
import { TowerSession, type TowerEvent, type TowerLink } from './torre-session.ts'
import { buildSync } from 'esbuild'
import { createRequire } from 'node:module'
import { runInThisContext } from 'node:vm'
import type { HostClient, HostTransport, parseEvent } from '../../../client/host-client.ts'

// VG-02: assina antes de ler, relê no aviso do Hub, guarda a última fotografia como antiga sem link e esquece outro Hub.
const snap = (hubId: string, n: number) => ({ version: 1, hubId, snapshotId: `s${n}`, collectedAt: n, spaceId: 'p', bots: [] })

class Source {
  hello: { hostId: string; rev: number } | null = { hostId: 'h1', rev: 1 }
  principalEpoch = 1
  log: string[] = []
  emit: ((e: TowerEvent) => void) | null = null
  reads = 0
  connectedClient: TowerLink | null = this.link()
  private listeners = new Set<() => void>()
  link(): TowerLink {
    return {
      call: async (method, body) => {
        this.log.push(`call ${method} ${JSON.stringify(body)}`)
        return snap(this.hello!.hostId, ++this.reads)
      },
      inSpace: (spaceId) => ({ events: (_since, _client, onEvent) => { this.log.push(`listen ${spaceId}`); this.emit = onEvent; return () => {} } }),
    }
  }
  subscribe(l: () => void) { this.listeners.add(l); return () => { this.listeners.delete(l) } }
  notify() { for (const l of this.listeners) l() }
}
const tick = (ms = 0) => new Promise((r) => setTimeout(r, ms))

test('live transport parses both raw invalidations and reloads the scoped snapshot', async () => {
  const source = buildSync({ entryPoints: [new URL('../../../client/host-client.ts', import.meta.url).pathname],
    bundle: true, platform: 'node', format: 'cjs', write: false }).outputFiles[0]!.text
  const module = { exports: {} }
  runInThisContext(`(function (module, exports, require) { ${source}\n})`)(module, module.exports, createRequire(import.meta.url))
  const { HostClient: Client, parseEvent: parse } = module.exports as { HostClient: typeof HostClient; parseEvent: typeof parseEvent }
  let reads = 0
  let emit!: (line: string) => void
  const transport: HostTransport = {
    async call(method) { assert.equal(method, 'donnaControlTower'); return snap('h1', ++reads) },
    stream(_path, onData) { emit = onData; return () => {} },
  }
  const store = { hello: { hostId: 'h1', rev: 1 }, connectedClient: new Client(transport), principalEpoch: 1, subscribe: () => () => {} }
  const session = new TowerSession()
  session.open(store, 'p')
  try {
    for (const type of ['donnaAttentionChanged', 'donnaControlTowerChanged']) {
      const before = reads
      for (const raw of [{ type, spaceId: 'p' }, { type, hubId: 'h1', spaceId: ' ' }, { type, hubId: 'other', spaceId: 'p' }, { type, hubId: 'h1', spaceId: 'other' }]) {
        emit(JSON.stringify(raw))
      }
      await tick(300)
      assert.equal(reads, before)
      const line = JSON.stringify({ type, spaceId: 'p', hubId: 'h1', text: 'private.example.invalid', count: 12 })
      assert.deepEqual(parse(line), { type, spaceId: 'p', hubId: 'h1' })
      emit(line)
      await tick(300)
      assert.equal(session.snapshot?.snapshotId, `s${before + 1}`)
    }
  } finally { session.close() }
})

test('badge fetches the scoped queue, rejects foreign hints, and clears a previous principal', async () => {
  const src = new Source()
  src.connectedClient = { ...src.link(), call: async (method, body) => {
    assert.equal(method, 'donnaAttention')
    assert.deepEqual(body, { spaceId: 'p', includeResolvedToday: false })
    return { version: 1, hubId: 'h1', spaceId: 'p', collectedAt: ++src.reads, items: [], resolvedToday: [], coverageGaps: [] }
  } }
  const session = new TowerSession(Date.now, 'badge')
  session.open(src, 'p')
  try {
    await tick()
    assert.equal(session.currentAttention(src, 'p')?.collectedAt, 1)
    src.emit!({ type: 'donnaAttentionChanged', spaceId: 'p', hubId: 'other' })
    await tick(275)
    assert.equal(src.reads, 1)
    src.emit!({ type: 'donnaAttentionChanged', spaceId: 'p', hubId: 'h1' })
    await tick(275)
    assert.equal(session.currentAttention(src, 'p')?.collectedAt, 2)
    src.principalEpoch++
    assert.equal(session.currentAttention(src, 'p'), null)
  } finally {
    session.close()
  }
})

test('assina antes de ler, relê no aviso, fica antiga sem link e esquece outro Hub', async () => {
  const src = new Source()
  const s = new TowerSession(() => 42)
  s.open(src, 'p')
  assert.deepEqual(src.log, ['listen p', 'call donnaControlTower {"hubId":"h1","spaceId":"p"}'])
  await tick()
  assert.equal(s.snapshot?.snapshotId, 's1')
  src.emit!({ type: 'donnaControlTowerChanged', spaceId: 'outro' })
  src.emit!({ type: 'donnaControlTowerChanged', spaceId: 'p' })
  src.emit!({ type: 'entry' })
  await tick(300)
  assert.equal(src.reads, 2, 'avisos seguidos viram uma leitura; outro space não relê')
  src.connectedClient = null
  src.notify()
  assert.equal(s.link, 'offline')
  assert.equal(s.stale, true)
  assert.equal(s.offlineSince, 42)
  assert.equal(s.snapshot?.snapshotId, 's2', 'a última fotografia continua, marcada como antiga')
  src.hello = { hostId: 'h2', rev: 1 }
  src.connectedClient = src.link()
  src.notify()
  assert.equal(s.snapshot, null)
  assert.equal(s.phase.kind, 'moved')
  s.close()
})

test('Space excluído (400 space_not_found) apaga a fotografia; falha passageira mantém a antiga com aviso', async () => {
  const src = new Source()
  let fail: { status: number; message: string } | null = null
  src.connectedClient = {
    call: async () => {
      if (fail) throw Object.assign(new Error(fail.message), { status: fail.status })
      return snap('h1', ++src.reads)
    },
    inSpace: () => ({ events: (_s, _c, onEvent) => { src.emit = onEvent; return () => {} } }),
  }
  const s = new TowerSession(() => 42)
  s.open(src, 'p')
  await tick()
  assert.equal(s.snapshot?.snapshotId, 's1')
  fail = { status: 500, message: 'database is locked' }
  s.reread()
  await tick()
  assert.equal(s.snapshot?.snapshotId, 's1', 'falha passageira não apaga')
  assert.equal(s.notice, 'reread')
  fail = { status: 400, message: 'space_not_found' }
  s.reread()
  await tick()
  assert.equal(s.snapshot, null, 'Space excluído não deixa tarefas, histórico nem títulos na tela')
  assert.deepEqual(s.phase, { kind: 'error', codigo: 'semAcesso' })
  s.close()
})

test('resposta atrasada de uma origem antiga não restaura a fotografia apagada', async () => {
  const src = new Source()
  let release: ((v: unknown) => void) | null = null
  let calls = 0
  const slow: TowerLink = {
    call: async () => { calls++; return calls === 1 ? snap('h1', 1) : new Promise((r) => { release = r }) },
    inSpace: () => ({ events: () => () => {} }),
  }
  src.connectedClient = slow
  const s = new TowerSession(() => 42)
  s.open(src, 'p')
  await tick()
  s.reread()
  await tick()
  const denied: TowerLink = { call: async () => { throw Object.assign(new Error('space_not_found'), { status: 400 }) }, inSpace: () => ({ events: () => () => {} }) }
  src.connectedClient = denied
  src.principalEpoch = 2
  src.notify()
  await tick()
  assert.equal(s.snapshot, null)
  release!(snap('h1', 9))
  await tick()
  assert.equal(s.snapshot, null, 'a leitura antiga chegou depois e foi descartada')
  assert.equal(s.phase.kind, 'error')
  s.close()
})

test('aviso spaces de outro Space relê e descarta a leitura em curso; Space excluído some sem outro evento', async () => {
  const src = new Source()
  let release: ((v: unknown) => void) | null = null
  let deleted = false
  let calls = 0
  let emit: ((e: TowerEvent) => void) | null = null
  src.connectedClient = {
    call: async () => {
      calls++
      if (calls === 1) return snap('h1', 1)
      if (calls === 2) return new Promise((r) => { release = r })
      if (deleted) throw Object.assign(new Error('space_not_found'), { status: 400 })
      return snap('h1', calls)
    },
    inSpace: () => ({ events: (_s, _c, onEvent) => { emit = onEvent; return () => {} } }),
  }
  const s = new TowerSession(() => 42)
  s.open(src, 'p')
  await tick()
  assert.equal(s.snapshot?.snapshotId, 's1')
  s.reread()
  await tick()
  deleted = true
  emit!({ type: 'spaces', spaceId: 'outro' })
  release!(snap('h1', 2))
  await tick()
  assert.notEqual(s.snapshot?.snapshotId, 's2', 'a leitura de antes da exclusão não pinta')
  await tick(300)
  assert.equal(s.snapshot, null)
  assert.deepEqual(s.phase, { kind: 'error', codigo: 'semAcesso' })
  s.close()
})

test('aviso spaces com a lista sem este Space apaga na hora, mesmo se a releitura nunca responder', async () => {
  const src = new Source()
  let calls = 0
  let release: ((v: unknown) => void) | null = null
  let emit: ((e: TowerEvent) => void) | null = null
  src.connectedClient = {
    call: async () => (++calls === 1 ? snap('h1', 1) : new Promise((r) => { release = r })),
    inSpace: () => ({ events: (_s, _c, onEvent) => { emit = onEvent; return () => {} } }),
  }
  const s = new TowerSession(() => 42)
  s.open(src, 'p')
  await tick()
  assert.equal(s.snapshot?.snapshotId, 's1')
  emit!({ type: 'spaces', spaceId: 'pessoal', snapshot: { version: 1, spaces: 'quebrado' } })
  await tick(300)
  assert.equal(calls, 2, 'lista inválida só relê, e a releitura fica pendente')
  assert.equal(s.snapshot?.snapshotId, 's1', 'lista inválida não confirma nada')
  emit!({ type: 'spaces', spaceId: 'pessoal', snapshot: { version: 1, spaces: [{ id: 'p' }, { id: 'q' }] } })
  assert.equal(s.snapshot?.snapshotId, 's1', 'lista com este Space não apaga')
  emit!({ type: 'spaces', spaceId: 'pessoal', snapshot: { version: 1, spaces: [{ id: 'q' }] } })
  assert.equal(s.snapshot, null)
  assert.deepEqual(s.phase, { kind: 'error', codigo: 'semAcesso' })
  release!(snap('h1', 9))
  await tick(300)
  assert.equal(s.snapshot, null, 'a leitura pendente que chega depois é descartada')
  assert.equal(s.phase.kind, 'error')
  s.close()
})
