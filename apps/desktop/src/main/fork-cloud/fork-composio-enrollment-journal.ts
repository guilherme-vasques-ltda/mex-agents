import { createHash, randomUUID } from 'node:crypto'
import { promises as fs } from 'node:fs'
import { join } from 'node:path'
import { readPrivateBytes } from './fork-private-file.ts'

type Pending = Readonly<{ context: string; generation: number }>
const hash = /^[0-9a-f]{64}$/

export function enrollmentJournal(root: string, namespace: string) {
  if (!hash.test(namespace)) throw new Error('enrollment_namespace_invalid')
  const path = join(root, `composio-enrollment-${namespace}.pending`)
  const sync = async () => {
    const dir = await fs.open(root, 'r')
    try { await dir.sync() } finally { await dir.close() }
  }
  return {
    async read(): Promise<Pending | null> {
      let bytes: Buffer
      try { bytes = await readPrivateBytes(path, 256) }
      catch (error) {
        if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error
        await sync()
        return null
      }
      const value = JSON.parse(bytes.toString('utf8')) as Partial<Pending> | null
      if (!value || Object.keys(value).length !== 2 || typeof value.context !== 'string' || !hash.test(value.context) ||
          typeof value.generation !== 'number' || !Number.isSafeInteger(value.generation) || value.generation <= 0)
        throw new Error('enrollment_pending_invalid')
      return { context: value.context, generation: value.generation }
    },
    async begin(pending: Pending) {
      const temp = join(root, `.composio-enrollment-${randomUUID()}.tmp`)
      const handle = await fs.open(temp, 'wx', 0o600)
      try {
        try {
          await handle.writeFile(JSON.stringify({ context: pending.context, generation: pending.generation }))
          await handle.sync()
        } finally { await handle.close() }
        await fs.link(temp, path)
        await sync()
      } finally { await fs.unlink(temp) }
    },
    async resolve() {
      await fs.unlink(path)
      await sync()
    },
  }
}

export const enrollmentContextCommitment = (fields: readonly (string | number)[]) =>
  createHash('sha256').update(JSON.stringify(['composio-confirmation-context-v1', ...fields])).digest('hex')
