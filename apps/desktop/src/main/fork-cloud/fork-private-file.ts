import { constants, promises as fs } from 'node:fs'

/** O_NOFOLLOW and handle metadata keep symbolic links and non-private files out.
 * This does not defend against the same OS account controlling the whole app. */
export async function readPrivateBytes(path: string, limit = 16_384): Promise<Buffer> {
  const handle = await fs.open(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK)
  try {
    const st = await handle.stat()
    if (!st.isFile() || st.size > limit || (process.getuid && (st.uid !== process.getuid() || (st.mode & 0o077) !== 0))) throw new Error('private_storage_unsafe')
    return await handle.readFile()
  } finally { await handle.close() }
}
