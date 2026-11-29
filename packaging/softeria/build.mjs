import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const pin = JSON.parse(readFileSync(new URL('pin.json', import.meta.url), 'utf8'))
const [target, destination] = process.argv.slice(2)
if (!Object.hasOwn(pin.nodeArchives, target) || !destination) {
  throw new Error('usage: node packaging/softeria/build.mjs <darwin-arm64|darwin-x64|linux-arm64|linux-x64> <mcp-artifacts directory>')
}
const output = resolve(destination)
const work = mkdtempSync(join(tmpdir(), 'softeria-package-'))
function verify(file, expected) {
  if (createHash('sha256').update(readFileSync(file)).digest('hex') !== expected) {
    throw new Error('Pinned Softeria package or runtime digest mismatch')
  }
}
async function download(url, file, expected) {
  const response = await fetch(url, { redirect: 'error', signal: AbortSignal.timeout(120_000) })
  if (!response.ok) throw new Error(`Unexpected download status: ${response.status}`)
  writeFileSync(file, Buffer.from(await response.arrayBuffer()))
  verify(file, expected)
}

try {
  const archive = join(work, 'softeria.tgz')
  const lock = join(work, 'package-lock.json')
  const nodeName = `node-v${pin.nodeVersion}-${target}`
  const nodeArchive = join(work, 'node.tgz')
  await Promise.all([
    download(`https://registry.npmjs.org/@softeria/ms-365-mcp-server/-/ms-365-mcp-server-${pin.version}.tgz`, archive, pin.tarballSha256),
    download(`https://raw.githubusercontent.com/Softeria/ms-365-mcp-server/${pin.commit}/package-lock.json`, lock, pin.lockSha256),
    download(`https://nodejs.org/dist/v${pin.nodeVersion}/${nodeName}.tar.gz`, nodeArchive, pin.nodeArchives[target]),
  ])
  execFileSync('tar', ['-xf', archive, '-C', work])
  execFileSync('tar', ['-xf', nodeArchive, '-C', work, `${nodeName}/bin/node`, `${nodeName}/LICENSE`])
  const pkg = join(work, 'package')
  copyFileSync(lock, join(pkg, 'package-lock.json'))
  execFileSync('npm', ['ci', '--ignore-scripts', '--omit=dev', '--omit=optional', '--no-audit', '--no-fund', '--no-progress'], { cwd: pkg, stdio: 'inherit' })
  rmSync(join(pkg, 'node_modules', '.bin'), { recursive: true, force: true })
  const bundleName = `softeria-${pin.version}.tar.gz`
  const bundle = join(work, bundleName)
  const tar = process.platform === 'darwin' ? 'gtar' : 'tar'
  execFileSync('sh', ['-c', '"$1" --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --mode=u+rwX,go+rX,go-w -cf bundle.tar dist node_modules package.json LICENSE && gzip -n -c bundle.tar > "$2"', 'sh', tar, bundle], { cwd: pkg })
  verify(bundle, pin.bundleSha256)
  const node = join(work, nodeName, 'bin', 'node')
  verify(node, pin.nodeBinaries[target])
  mkdirSync(output, { recursive: true })
  copyFileSync(bundle, join(output, bundleName))
  execFileSync('sh', ['-c', 'gzip -n -c "$1" > "$2"', 'sh', node, join(output, `${nodeName}.gz`)])
  copyFileSync(join(work, nodeName, 'LICENSE'), join(output, `${nodeName}.LICENSE`))
} finally {
  rmSync(work, { recursive: true, force: true })
}
