package com.codync.android.core.fork

import com.codync.android.core.RelayCrypto
import com.codync.android.core.base64Url
import com.codync.android.core.decodeBase64Url
import kotlinx.serialization.Serializable
import java.security.MessageDigest

object ForkComposioEnrollment {
    private const val limit = 9_007_199_254_740_991L
    private val field = Regex("[A-Za-z0-9_-]{1,128}")

    @Serializable
    data class Challenge(
        val environment: String, val ownerRef: String, val hubKey: String, val deviceKey: String,
        val anchorGeneration: Long, val pairingGeneration: Long, val operation: String,
        val revokedGeneration: Long? = null, val nonce: String, val issuedAt: Long, val expiresAt: Long,
    ) {
        internal fun transcript(domain: String) = listOf(
            domain, environment, ownerRef, hubKey, deviceKey, anchorGeneration, pairingGeneration,
            operation, revokedGeneration ?: 0L, nonce, issuedAt, expiresAt,
        ).joinToString("\u0000").encodeToByteArray()
    }

    @Serializable
    data class PairingRecord(
        val environment: String, val ownerRef: String, val pairedDeviceKey: String, val deviceKey: String,
        val ownerDigest: String, val anchorGeneration: Long, val pairingGeneration: Long,
        val expiresAt: Long, val signature: String,
    ) {
        internal fun transcript() = listOf(
            "mexerica-composio-pairing-record-v2", environment, ownerRef, pairedDeviceKey, deviceKey,
            ownerDigest, anchorGeneration, pairingGeneration, expiresAt,
        ).joinToString("\u0000").encodeToByteArray()
    }

    @Serializable
    data class Envelope(val challenge: Challenge, val workerSignature: String, val pairingRecord: PairingRecord)

    data class Roots(val worker: String, val admin: String)
    data class Binding(
        val environment: String, val ownerRef: String, val pairedDeviceKey: String, val ownerDigest: String,
        val hubKey: String, val deviceKey: String, val anchorGeneration: Long, val pairingGeneration: Long,
    )

    fun verify(envelope: Envelope, roots: Roots?, binding: Binding?, now: Long) {
        requireNotNull(roots)
        requireNotNull(binding)
        val c = envelope.challenge
        val r = envelope.pairingRecord
        require(c.environment == binding.environment && c.environment == r.environment && field.matches(c.environment))
        require(c.ownerRef == binding.ownerRef && c.ownerRef == r.ownerRef && field.matches(c.ownerRef))
        require(c.hubKey == binding.hubKey && c.deviceKey == binding.deviceKey && c.deviceKey == r.deviceKey)
        require(binding.pairedDeviceKey == r.pairedDeviceKey && binding.ownerDigest == r.ownerDigest)
        require(c.anchorGeneration in 1..limit && c.anchorGeneration == binding.anchorGeneration && c.anchorGeneration == r.anchorGeneration)
        require(c.pairingGeneration in 1..limit && c.pairingGeneration == binding.pairingGeneration && c.pairingGeneration == r.pairingGeneration)
        require(when (c.operation) {
            "create" -> c.revokedGeneration == null || c.revokedGeneration == 0L
            "replace" -> c.revokedGeneration?.let { it in 1..limit } == true
            else -> false
        })
        require(c.issuedAt > 0 && c.issuedAt <= now && now < c.expiresAt && c.expiresAt <= r.expiresAt &&
            r.expiresAt <= limit && c.expiresAt - c.issuedAt <= 120_000)
        val keys = listOf(roots.worker, roots.admin, r.pairedDeviceKey, c.deviceKey, c.hubKey)
        require(keys.toSet().size == 5)
        (keys + listOf(c.nonce, r.ownerDigest)).forEach { require(it.length == 43); it.decodeBase64Url(32) }
        require(envelope.workerSignature.length == 86 && r.signature.length == 86)
        require(RelayCrypto.verify(roots.worker.decodeBase64Url(32), c.transcript("mexerica-composio-enroll-worker-v2"),
            envelope.workerSignature.decodeBase64Url(64)))
        require(RelayCrypto.verify(roots.admin.decodeBase64Url(32), r.transcript(), r.signature.decodeBase64Url(64)))
    }

    fun fingerprint(challenge: Challenge): String =
        MessageDigest.getInstance("SHA-256").digest(challenge.hubKey.decodeBase64Url(32))
            .take(8).joinToString("") { "%02X".format(it) }

    fun publicKey(seed: ByteArray): String = RelayCrypto.signingPublic(seed).base64Url()

    fun sign(challenge: Challenge, seed: ByteArray): String {
        require(seed.size == 32 && publicKey(seed) == challenge.deviceKey)
        return RelayCrypto.sign(seed, challenge.transcript("mexerica-composio-enroll-device-v2")).base64Url()
    }
}
