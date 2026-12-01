import type { Deployment } from './principal'

/** A health response only compares the independently configured public summary. */
export function matchesDeployment(expected: Deployment, value: unknown): boolean {
  if (!value || typeof value !== 'object') return false
  const response = value as { ok?: unknown; deployment?: unknown }
  if (response.ok !== true || !response.deployment || typeof response.deployment !== 'object') return false
  const actual = response.deployment as Record<string, unknown>
  return actual.deploymentId === expected.deploymentId && actual.env === expected.env && actual.issuer === expected.issuer && actual.origin === expected.origin && actual.manifestHash === expected.manifestHash
}

import { createHash } from 'node:crypto'
import { constants, promises as fs } from 'node:fs'
import { dirname, join } from 'node:path'
import { app, safeStorage } from 'electron'
import { b64url, computerIdOf, officialA2Commit, sasCode, sasCommit, unb64url, verifyEd25519 } from './crypto'
import { deviceSigner } from './device-keys'
import type { Principal } from './principal'
import type { AccountApi } from './account-api'

export interface HubPin { readonly computerId: string; readonly signKey: string; readonly source: 'A1' | 'A2' | 'ACS4'; readonly grantId?: string; readonly officialA2?: true }
/** Historical receipt issued only by Enrollment after its closed ceremony. It is
 * not a cloud grant and never authorizes the Hub handshake by itself. */
export interface PinReceipt extends HubPin {
  readonly source: 'A1' | 'A2'
  readonly version: 2
  readonly namespace: string
  readonly deviceKey: string
  readonly requestId: string
  readonly grantId: string
  readonly attemptId: string
  readonly deviceNonce: string
  readonly hostNonce: string
  readonly commit: string
  readonly code: string
  readonly deadline: number
  readonly confirmedAt: number
  readonly localTranscript: string | null
}
export interface PublicationIdentity { readonly attemptId: string; readonly sha256: string }
export interface StoredPin { readonly receipt: PinReceipt; readonly signature: string }
export const pinPath = (principal: Principal, computerId: string) => join(app.getPath('userData'), `hub-pin-${createHash('sha256').update(JSON.stringify([principal.namespace, computerId])).digest('hex')}.bin`)
export function pinMessage(receipt: PinReceipt): Uint8Array {
  // Fixed order, own domain: never reuse a signature made for HTTP or a relay.
  return Buffer.from(JSON.stringify(['donna/pin-receipt/v2', receipt.version, receipt.namespace, receipt.computerId, receipt.signKey, receipt.source, receipt.deviceKey, receipt.requestId, receipt.grantId, receipt.attemptId, receipt.deviceNonce, receipt.hostNonce, receipt.commit, receipt.code, receipt.deadline, receipt.confirmedAt, receipt.localTranscript]))
}
export function securePinsAvailable(): boolean {
  return safeStorage.isEncryptionAvailable() && !(process.platform === 'linux' && safeStorage.getSelectedStorageBackend() === 'basic_text')
}
function check(principal: Principal) { if (!principal.current()) throw new Error('Account session changed.') }
function verifyReceipt(principal: Principal, computerId: string, value: StoredPin): { receipt: PinReceipt; officialA2: boolean } {
  check(principal)
  const r = value?.receipt
  const host = unb64url(r?.signKey, 32), device = unb64url(r?.deviceKey, 32)
  const nd = unb64url(r?.deviceNonce, 32), nh = unb64url(r?.hostNonce, 32), sig = unb64url(value?.signature, 64)
  const officialA2 = r?.source === 'A2' && !!device && !!nd && r.commit === b64url(officialA2Commit(device, nd))
  if (!r || r.version !== 2 || r.namespace !== principal.namespace || r.computerId !== computerId || !host || !device || !nd || !nh || !sig || computerIdOf(host) !== computerId ||
    (r.source !== 'A1' && r.source !== 'A2') || !/^req_[A-Za-z0-9_-]{1,60}$/.test(r.requestId) || !/^grt_[A-Za-z0-9_-]{1,60}$/.test(r.grantId) || !unb64url(r.attemptId, 16) ||
    (!officialA2 && r.commit !== b64url(sasCommit(device, nd))) || r.code !== sasCode(host, device, nd, nh) || !Number.isSafeInteger(r.confirmedAt) || !Number.isSafeInteger(r.deadline) || r.confirmedAt <= 0 || r.confirmedAt > r.deadline ||
    (r.source === 'A1' ? !unb64url(r.localTranscript, 32) : r.localTranscript !== null) || !verifyEd25519(device, sig, pinMessage(r))) throw new Error('Invalid stored pin provenance.')
  return { receipt: r, officialA2 }
}

export async function verifyPin(principal: Principal, computerId: string, value: StoredPin): Promise<HubPin> {
  const { receipt: r, officialA2 } = verifyReceipt(principal, computerId, value)
  const signer = await deviceSigner(principal, 'read')
  check(principal)
  if (b64url(signer.publicKey) !== r.deviceKey) throw new Error('Different device generation.')
  return Object.freeze({ computerId, signKey: r.signKey, source: r.source, grantId: r.grantId, ...(officialA2 ? { officialA2: true } as const : {}) })
}
/** O_NOFOLLOW and handle metadata keep a symbolic link out of the pin store.
 * This does not defend against the same OS account controlling the whole app. */
export async function readPinBytes(path: string, limit = 16_384): Promise<Buffer> {
  const handle = await fs.open(path, constants.O_RDONLY | constants.O_NOFOLLOW)
  try {
    const st = await handle.stat()
    if (!st.isFile() || st.size > limit || (process.getuid && (st.uid !== process.getuid() || (st.mode & 0o077) !== 0))) throw new Error('Unsafe pin storage.')
    return await handle.readFile()
  } finally { await handle.close() }
}
/** Legacy labels are not promoted. A pending publication must be reconciled
 * explicitly, never treated as committed by a reconnect or a restart. */
export async function readPin(principal: Principal, computerId: string): Promise<HubPin | null> {
  check(principal)
  if (!unb64url(computerId, 16) || !securePinsAvailable()) throw new Error('Secure pin storage unavailable.')
  const path = pinPath(principal, computerId)
  try { await fs.lstat(`${path}.pending`); throw Object.assign(new Error('Pin publication unconfirmed.'), { code: 'PIN_PUBLICATION_PENDING' }) }
  catch (error) { if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error }
  check(principal)
  let data: Buffer
  try { data = await readPinBytes(path) }
  catch (error) { if ((error as NodeJS.ErrnoException).code === 'ENOENT' && principal.current()) return null; throw error }
  check(principal)
  const stored = JSON.parse(safeStorage.decryptString(data)) as StoredPin
  const pin = (stored?.receipt as { version?: unknown })?.version === 3
    ? await (await import('./bootstrap-pin')).verifyBootstrapPin(principal, computerId, stored)
    : await verifyPin(principal, computerId, stored)
  check(principal)
  try { await fs.lstat(`${path}.pending`); throw Object.assign(new Error('Pin publication unconfirmed.'), { code: 'PIN_PUBLICATION_PENDING' }) }
  catch (error) { if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error }
  check(principal)
  return pin
}

export async function prepareOfficialPin(principal: Principal, computerId: string, signKey: string, api: AccountApi): Promise<boolean> {
  const path = pinPath(principal, computerId)
  const noPending = async () => {
    try { await fs.lstat(`${path}.pending`); return false }
    catch (error) { if ((error as NodeJS.ErrnoException).code === 'ENOENT') return true; throw error }
  }
  check(principal)
  if (!securePinsAvailable()) return false
  if (!(await noPending())) throw Object.assign(new Error(), { code: 'PIN_PUBLICATION_PENDING' })
  let data: Buffer
  try { data = await readPinBytes(path) }
  catch (error) { if ((error as NodeJS.ErrnoException).code === 'ENOENT') return principal.current() && await noPending(); throw error }
  const { receipt, officialA2 } = verifyReceipt(principal, computerId, JSON.parse(safeStorage.decryptString(data)) as StoredPin)
  if (!officialA2 || receipt.signKey !== signKey) return false
  if ((await api.execute({ kind: 'health' })).kind !== 'ok' || !principal.current()) return false
  const result = await api.execute({ kind: 'listGrants', computerId })
  if (!principal.current() || result.kind !== 'ok' || !Array.isArray(result.value.grants)) return false
  if (result.value.grants.some(g => !g || typeof g !== 'object' || typeof g.grantId !== 'string' ||
    !/^grt_[A-Za-z0-9_-]{1,60}$/.test(g.grantId) || g.grantId === receipt.grantId)) return false
  if (!(await noPending()) || !(await readPinBytes(path)).equals(data)) return false
  check(principal)
  const archive = `${path}.revoked-${receipt.grantId}`
  try { await fs.link(path, archive) }
  catch (error) { if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error }
  if (!(await readPinBytes(archive)).equals(data)) return false
  const dir = await fs.open(dirname(path), 'r')
  try {
    await dir.sync()
    if (!(await noPending()) || !(await readPinBytes(path)).equals(data)) return false
    check(principal)
    await fs.unlink(path)
    await dir.sync()
    return principal.current()
  } finally { await dir.close() }
}

/** Explicit reconciliation of the same fully written, signed pending receipt.
 * Never repeats claim/approval or chooses a replacement pin. A partial pending
 * file or a different existing pin stays quarantined for local recovery. */
export async function reconcilePin(principal: Principal, computerId: string, expected?: PublicationIdentity, captured?: (identity: PublicationIdentity) => void, requireOfficialA2 = false): Promise<(HubPin & { reconciled: boolean }) | null> {
  check(principal)
  if (!unb64url(computerId, 16) || !securePinsAvailable()) throw new Error('Secure pin storage unavailable.')
  const path = pinPath(principal, computerId), pending = `${path}.pending`
  if (expected && (!unb64url(expected.attemptId, 16) || !/^[a-f0-9]{64}$/.test(expected.sha256))) throw new Error('Invalid retained publication identity.')
  const qualify = async (data: Buffer): Promise<PublicationIdentity> => {
    const value = JSON.parse(safeStorage.decryptString(data)) as StoredPin
    const pin = await verifyPin(principal, computerId, value); check(principal)
    if (requireOfficialA2 && !pin.officialA2) throw Object.assign(new Error(), { code: 'PIN_PUBLICATION_NOT_OFFICIAL_A2' })
    const identity = { attemptId: value.receipt.attemptId, sha256: createHash('sha256').update(data).digest('hex') }
    if (expected && (identity.attemptId !== expected.attemptId || identity.sha256 !== expected.sha256)) throw new Error('Different retained publication.')
    return identity
  }
  let data: Buffer
  try { data = await readPinBytes(pending) }
  catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error
    if (!expected) { const pin = await readPin(principal, computerId); return pin ? { ...pin, reconciled: false } : null }
    // The previous operation may have removed pending before cancellation/fsync.
    // Only its retained exact bytes and receipt identity can finish the sync.
    data = await readPinBytes(path); check(principal)
    await qualify(data); check(principal)
    const file = await fs.open(path, constants.O_RDONLY | constants.O_NOFOLLOW)
    try { await file.sync(); check(principal) } finally { await file.close() }
    const dir = await fs.open(dirname(path), 'r')
    try { await dir.sync(); check(principal) } finally { await dir.close() }
    const pin = await readPin(principal, computerId); check(principal)
    if (!(await readPinBytes(path)).equals(data)) throw new Error('Stored publication changed.')
    check(principal)
    return pin ? { ...pin, reconciled: true } : null
  }
  check(principal)
  const identity = await qualify(data); check(principal)
  // Capture provenance before the first filesystem change, including unlink.
  captured?.(identity); check(principal)
  const file = await fs.open(pending, constants.O_RDONLY | constants.O_NOFOLLOW)
  try { await file.sync() } finally { await file.close() }
  check(principal)
  if (!(await readPinBytes(pending)).equals(data)) throw new Error('Pending pin changed.')
  check(principal)
  try { await fs.link(pending, path) }
  catch (error) { if ((error as NodeJS.ErrnoException).code !== 'EEXIST') throw error }
  check(principal)
  if (!(await readPinBytes(path)).equals(data)) throw new Error('Different stored pin.')
  check(principal)
  const dir = await fs.open(dirname(path), 'r')
  try {
    await dir.sync(); check(principal)
    await fs.unlink(pending)
    await dir.sync(); check(principal)
  } finally { await dir.close() }
  const pin = await readPin(principal, computerId)
  return pin ? { ...pin, reconciled: true } : null
}
