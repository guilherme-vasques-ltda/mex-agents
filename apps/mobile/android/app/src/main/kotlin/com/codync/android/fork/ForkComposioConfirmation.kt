package com.codync.android.fork

import android.app.Activity
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.os.SystemClock
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import com.codync.android.R
import com.codync.android.core.fork.ForkComposioEnrollment as Enrollment
import java.io.DataInputStream
import java.io.File
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.coroutines.resume
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

internal object ForkComposioConfirmation {
    private const val keystore = "AndroidKeyStore"
    private const val ivSize = 12
    private val registration = Mutex()

    suspend fun confirm(
        activity: Activity,
        envelope: Enrollment.Envelope,
        roots: Enrollment.Roots?,
        current: () -> Enrollment.Binding?,
    ): String = withContext(Dispatchers.Main.immediate) {
        val observed = System.currentTimeMillis()
        val started = SystemClock.elapsedRealtime()
        fun check() = Enrollment.verify(envelope, roots, current(),
            maxOf(System.currentTimeMillis(), observed + SystemClock.elapsedRealtime() - started))
        check()
        val c = envelope.challenge
        val alias = alias(c.environment, c.ownerRef)
        val key = KeyStore.getInstance(keystore).apply { load(null) }.getKey(alias, null) as? SecretKey
            ?: error("Confirmation key unavailable")
        val file = storage(activity, alias)
        val sealed = ByteArray(ivSize + 32 + 16)
        DataInputStream(file.openRead()).use { input ->
            input.readFully(sealed)
            require(input.read() == -1)
        }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed.copyOfRange(0, ivSize)))
        val reason = if (c.operation == "create") R.string.composio_enrollment_confirm else R.string.composio_enrollment_replace
        authenticate(activity, reason, Enrollment.fingerprint(c), cipher)
        ensureActive()
        check()
        val seed = cipher.doFinal(sealed, ivSize, sealed.size - ivSize)
        try {
            check()
            ensureActive()
            Enrollment.sign(c, seed)
        } finally {
            seed.fill(0)
        }
    }

    suspend fun createForRegistration(activity: Activity, environment: String, ownerRef: String): String =
        withContext(Dispatchers.Main.immediate) {
            registration.withLock {
                val alias = alias(environment, ownerRef)
                val store = KeyStore.getInstance(keystore).apply { load(null) }
                val file = storage(activity, alias)
                require(!store.containsAlias(alias) && !file.baseFile.exists())
                val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, keystore)
                val spec = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setKeySize(256)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setUserAuthenticationRequired(true)
                    .setInvalidatedByBiometricEnrollment(true)
                if (Build.VERSION.SDK_INT >= 30) {
                    spec.setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
                }
                generator.init(spec.build())
                val key = generator.generateKey()
                try {
                    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                    cipher.init(Cipher.ENCRYPT_MODE, key)
                    authenticate(activity, R.string.composio_enrollment_key, "", cipher)
                    ensureActive()
                    val seed = ByteArray(32).also(SecureRandom()::nextBytes)
                    try {
                        val publicKey = Enrollment.publicKey(seed)
                        val sealed = cipher.doFinal(seed)
                        require(cipher.iv.size == ivSize)
                        val write = file.startWrite()
                        try {
                            write.write(cipher.iv)
                            write.write(sealed)
                            file.finishWrite(write)
                        } catch (error: Exception) {
                            file.failWrite(write)
                            throw error
                        }
                        publicKey
                    } finally {
                        seed.fill(0)
                    }
                } catch (error: Exception) {
                    store.deleteEntry(alias)
                    throw error
                }
            }
        }

    private suspend fun authenticate(activity: Activity, reason: Int, fingerprint: String, cipher: Cipher) {
        require(!activity.isFinishing && !activity.isDestroyed)
        val accepted = suspendCancellableCoroutine { continuation ->
            val cancellation = CancellationSignal()
            continuation.invokeOnCancellation { cancellation.cancel() }
            val prompt = BiometricPrompt.Builder(activity)
                .setTitle(activity.getString(reason, fingerprint))
                .setConfirmationRequired(true)
                .setNegativeButton(activity.getString(android.R.string.cancel), activity.mainExecutor) { _, _ ->
                    if (continuation.isActive) continuation.resume(false)
                }
            if (Build.VERSION.SDK_INT >= 30) {
                prompt.setAllowedAuthenticators(android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG)
            }
            prompt.build().authenticate(BiometricPrompt.CryptoObject(cipher), cancellation, activity.mainExecutor,
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                        if (continuation.isActive) continuation.resume(result.cryptoObject?.cipher === cipher)
                    }
                    override fun onAuthenticationError(code: Int, message: CharSequence) {
                        if (continuation.isActive) continuation.resume(false)
                    }
                })
        }
        require(accepted && !activity.isFinishing && !activity.isDestroyed)
    }

    private fun storage(activity: Activity, alias: String) = AtomicFile(File(activity.noBackupFilesDir, alias))

    private fun alias(environment: String, ownerRef: String): String {
        val field = Regex("[A-Za-z0-9_-]{1,128}")
        require(field.matches(environment) && field.matches(ownerRef))
        val digest = MessageDigest.getInstance("SHA-256").digest("$environment\u0000$ownerRef".encodeToByteArray())
        return "mexerica-composio-" + digest.joinToString("") { "%02x".format(it) }
    }
}
