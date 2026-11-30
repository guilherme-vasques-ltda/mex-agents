package com.codync.android.core.fork

import com.codync.android.core.RelayCrypto
import com.codync.android.core.base64Url
import com.codync.android.core.decodeBase64Url
import com.codync.android.core.fork.ForkComposioEnrollment as Enrollment
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class ForkComposioEnrollmentTest {
    @Test fun transcriptMatchesTheEnrollmentV2Vector() {
        val challenge = Enrollment.Challenge(
            "teste", "titular_opaco", ByteArray(32) { 1 }.base64Url(), ByteArray(32) { 2 }.base64Url(),
            6, 19, "replace", 17, ByteArray(32) { 3 }.base64Url(), 100, 200,
        )
        val expected = listOf(
            "mexerica-composio-enroll-worker-v2", "teste", "titular_opaco",
            "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE",
            "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI", "6", "19", "replace", "17",
            "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM", "100", "200",
        ).joinToString("\u0000").encodeToByteArray()
        assertArrayEquals(expected, challenge.transcript("mexerica-composio-enroll-worker-v2"))
    }

    @Test fun onlyIndependentRootsAndCurrentBindingPermitConfirmation() {
        val admin = ByteArray(32) { 21 }
        val worker = ByteArray(32) { 22 }
        val device = ByteArray(32) { 23 }
        val key = Enrollment.publicKey(device)
        val hub = Enrollment.publicKey(ByteArray(32) { 24 })
        val paired = Enrollment.publicKey(ByteArray(32) { 25 })
        val digest = ByteArray(32) { 26 }.base64Url()
        val challenge = Enrollment.Challenge(
            "isolado", "titular_ficticio", hub, key, 1, 2, "create", null, ByteArray(32) { 27 }.base64Url(), 100, 200,
        )
        val record = Enrollment.PairingRecord("isolado", "titular_ficticio", paired, key, digest, 1, 2, 220, "")
        val envelope = Enrollment.Envelope(challenge,
            RelayCrypto.sign(worker, challenge.transcript("mexerica-composio-enroll-worker-v2")).base64Url(),
            record.copy(signature = RelayCrypto.sign(admin, record.transcript()).base64Url()))
        val roots = Enrollment.Roots(Enrollment.publicKey(worker), Enrollment.publicKey(admin))
        val binding = Enrollment.Binding("isolado", "titular_ficticio", paired, digest, hub, key, 1, 2)
        Enrollment.verify(envelope, roots, binding, 101)
        assertThrows(IllegalArgumentException::class.java) { Enrollment.verify(envelope, null, binding, 101) }
        assertThrows(IllegalArgumentException::class.java) { Enrollment.verify(envelope, roots, binding.copy(pairingGeneration = 3), 101) }
        assertThrows(IllegalArgumentException::class.java) { Enrollment.verify(envelope, roots, binding, 200) }
        assertThrows(IllegalArgumentException::class.java) { Enrollment.verify(envelope.copy(workerSignature = record.signature), roots, binding, 101) }
        assertTrue(RelayCrypto.verify(key.decodeBase64Url(32), challenge.transcript("mexerica-composio-enroll-device-v2"),
            Enrollment.sign(challenge, device).decodeBase64Url(64)))
    }
}
