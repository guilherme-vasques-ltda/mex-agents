import { createHash } from 'node:crypto'

const fields = ['clerkPublishableKey', 'clerkFrontendOrigin', 'clerkProxyOrigin', 'clerkTokenOrigin'] as const
type PublicAccount = Record<typeof fields[number], string>
const relayFields = ['cloudURL', 'deploymentId', 'manifestHash'] as const
type PublicRelay = Record<typeof relayFields[number], string>
const enrollmentFields = ['composioAdminRoot', 'composioWorkerRoot'] as const
type PublicEnrollment = Record<typeof enrollmentFields[number], string>

function httpsOrigin(value: string) {
  if (!/^https:\/\/(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z][a-z0-9-]*$/.test(value)) return false
  try { return new URL(value).origin === value } catch { return false }
}

export function officialAccount(input: unknown): (PublicAccount & Partial<PublicRelay & PublicEnrollment> & { environment: 'main' }) | null {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return null
  const config = input as Record<string, unknown>
  const withRelay = relayFields.some(key => Object.hasOwn(config, key))
  const withEnrollment = enrollmentFields.some(key => Object.hasOwn(config, key))
  if (config.environment !== 'main' || (withEnrollment && !withRelay) ||
      Object.keys(config).length !== fields.length + 1 + (withRelay ? relayFields.length : 0) + (withEnrollment ? enrollmentFields.length : 0) ||
      !fields.every(key => Object.hasOwn(config, key) && typeof config[key] === 'string')) return null
  const { clerkPublishableKey, clerkFrontendOrigin, clerkProxyOrigin, clerkTokenOrigin } = config as PublicAccount
  if (![clerkFrontendOrigin, clerkProxyOrigin, clerkTokenOrigin].every(httpsOrigin) || !clerkPublishableKey.startsWith('pk_live_')) return null
  const encoded = Buffer.from(`${new URL(clerkFrontendOrigin).hostname}$`).toString('base64')
  if (clerkPublishableKey !== `pk_live_${encoded}` && clerkPublishableKey !== `pk_live_${encoded.replace(/=+$/, '')}`) return null
  const login = { environment: 'main' as const, clerkPublishableKey, clerkFrontendOrigin, clerkProxyOrigin, clerkTokenOrigin }
  if (!withRelay) return login
  if (!relayFields.every(key => Object.hasOwn(config, key) && typeof config[key] === 'string')) return null
  const { cloudURL, deploymentId, manifestHash } = config as PublicRelay
  if (!httpsOrigin(cloudURL) || !/^[A-Za-z0-9_-]{1,128}$/.test(deploymentId) || !/^[a-f0-9]{64}$/.test(manifestHash)) return null
  const relay = { ...login, cloudURL, deploymentId, manifestHash }
  if (!withEnrollment) return relay
  const { composioAdminRoot, composioWorkerRoot } = config
  const key = (raw: unknown): raw is string => typeof raw === 'string' && /^[A-Za-z0-9_-]{43}$/.test(raw) &&
    Buffer.from(raw, 'base64url').toString('base64url') === raw
  if (!key(composioAdminRoot) || !key(composioWorkerRoot) || composioAdminRoot === composioWorkerRoot) return null
  return { ...relay, composioAdminRoot, composioWorkerRoot }
}

export function officialConfigHash(config: NonNullable<ReturnType<typeof officialAccount>>): string {
  return createHash('sha256').update(JSON.stringify(config)).digest('hex')
}

export function officialAccountPlist(plist: string) {
  const body = /^(?:<\?xml [^<>]*\?>\s*)?(?:<!DOCTYPE plist PUBLIC "-\/\/Apple\/\/DTD PLIST 1\.0\/\/EN" "http:\/\/www\.apple\.com\/DTDs\/PropertyList-1\.0\.dtd">\s*)?<plist version="1\.0">\s*<dict>([\s\S]*?)<\/dict>\s*<\/plist>\s*$/.exec(plist.trim())?.[1]
  if (body === undefined) return null
  const values: Record<string, unknown> = { environment: 'main' }
  let remaining = body.replace(/<!--[\s\S]*?-->/g, '').trim()
  while (remaining.length) {
    const pair = /^<key>(\w+)<\/key>\s*<string>([^<]*)<\/string>\s*/.exec(remaining)
    if (!pair) return null
    const [, field, value] = pair
    if (![...fields, ...relayFields, ...enrollmentFields].some(key => key === field) || Object.hasOwn(values, field)) return null
    values[field] = value.trim()
    remaining = remaining.slice(pair[0].length)
  }
  return officialAccount(values)
}
