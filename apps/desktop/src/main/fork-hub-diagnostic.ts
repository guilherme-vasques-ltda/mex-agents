import { closeSync, constants, fstatSync, openSync, readSync } from 'node:fs'
import { join } from 'node:path'
import { privateDirectory, validatePrivateFile, writePrivateFile } from '../shared/fork-private-files.ts'

const codes = [
  'starting', 'running', 'stopped', 'start_failed', 'stop_failed', 'exited',
  'service_exists', 'service_unverified', 'preferences_failed', 'uninstall_failed',
] as const
export type HubDiagnostic = typeof codes[number]

export function recordHubDiagnostic(userData: string, code: HubDiagnostic): void {
  if (!codes.includes(code)) return
  try {
    writePrivateFile(join(userData, 'hub-diagnostic', 'host.log'), `${code}\n`)
  } catch {}
}

export function readHubDiagnostic(userData: string): HubDiagnostic | null {
  try {
    const dir = privateDirectory(join(userData, 'hub-diagnostic'), false)
    const fd = openSync(join(dir, 'host.log'), constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
    try {
      validatePrivateFile(fstatSync(fd))
      const bytes = Buffer.alloc(32)
      const size = readSync(fd, bytes, 0, bytes.length, 0)
      return codes.find((code) => `${code}\n` === bytes.toString('utf8', 0, size)) ?? null
    } finally {
      closeSync(fd)
    }
  } catch {
    return null
  }
}
