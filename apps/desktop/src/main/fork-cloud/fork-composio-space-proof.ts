import { unb64url } from './crypto.ts'

export function parseComposioSpaceProof(proof: unknown, now: number) {
  if (typeof proof !== 'string' || proof.length > 210) return null
  const fields = proof.split('.')
  const [version, spaceId, requestId, grantId, issued, expires, signature] = fields
  if (fields.length !== 7 || version !== 'v1' || spaceId !== '' || grantId !== '' || !unb64url(requestId, 32) ||
      !/^[1-9][0-9]{0,15}$/.test(issued) || !/^[1-9][0-9]{0,15}$/.test(expires) || !unb64url(signature, 64)) return null
  const issuedAt = Number(issued), deadline = Number(expires)
  if (!Number.isSafeInteger(issuedAt) || !Number.isSafeInteger(deadline) ||
      issuedAt > now + 30_000 || deadline <= now || deadline <= issuedAt || deadline - issuedAt > 30_000) return null
  return { requestId, deadline }
}
