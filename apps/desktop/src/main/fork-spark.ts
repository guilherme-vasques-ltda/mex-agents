import { execFile } from 'node:child_process'
import { realpath } from 'node:fs/promises'
import { dirname } from 'node:path'
import { promisify } from 'node:util'

const exec = promisify(execFile)
const requirement = 'anchor apple generic and certificate leaf[subject.OU] = "3L68KQB4HG" and (identifier "com.readdle.SparkDesktop" or identifier "com.readdle.SparkDesktop.appstore")'
const environment = { PATH: '/usr/bin:/bin', LANG: 'C' }

async function sparkDesktop() {
  if (process.platform !== 'darwin') return null
  const cli = await realpath('/usr/local/bin/spark')
  const bundle = /^(\/.+\/Spark Desktop\.app)\/Contents\/(?:[^/]+\/)*SparklyRemote$/.exec(cli)?.[1]
  if (!bundle) return null
  await exec('/usr/bin/codesign', ['--verify', '--strict', '--deep', '-R', requirement, bundle], {
    env: environment, timeout: 15_000, maxBuffer: 4096,
  })
  return { bundle, cli }
}

export function parseSparkVersion(output: string): string | null {
  return /^(?:(?:spark|SparklyRemote)(?:\s+version:?)?\s+)?v?(\d{1,4}\.\d{1,4}\.\d{1,4})$/i.exec(output.trim())?.[1] ?? null
}

export async function sparkVersion(): Promise<string | null> {
  try {
    const found = await sparkDesktop()
    if (!found) return null
    const { stdout } = await exec(found.cli, ['--version'], {
      cwd: dirname(found.cli), env: environment, timeout: 3000, maxBuffer: 1024,
    })
    return parseSparkVersion(stdout)
  } catch {
    return null
  }
}

export async function openSparkDesktop(): Promise<boolean> {
  try {
    const found = await sparkDesktop()
    if (!found) return false
    await exec('/usr/bin/open', ['-a', found.bundle], { env: environment, timeout: 5000, maxBuffer: 1024 })
    return true
  } catch {
    return false
  }
}
