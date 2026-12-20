package br.ttwwnn.keep

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.math.BigInteger
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The device's keys, in its Keystore and never out of it (docs/android.md, "Segurança"): the one that logs in to the
 * paired computers, and the one that seals the password of a computer whose sshd takes only a password. Neither asks
 * for the screen unlocked: the app's page (AparelhoPlugin) and the assistant, over the lock screen (Assistente.kt),
 * both use them.
 */
internal object Chaves {
    private const val APELIDO = "keep-aparelho"
    private const val APELIDO_DO_COFRE = "keep-senhas"

    fun keystore(): KeyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    /** The key, made the first time it is asked for: P-256, for signing only, in StrongBox where there is one. Its
     *  private half never leaves the Keystore, and the Keystore is never in a backup. */
    fun publica(contexto: Context): ECPublicKey {
        keystore().getCertificate(APELIDO)?.let { return it.publicKey as ECPublicKey }
        fun gera(forte: Boolean) {
            val spec = KeyGenParameterSpec.Builder(APELIDO, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
            if (forte && Build.VERSION.SDK_INT >= 28) spec.setIsStrongBoxBacked(true)
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").apply {
                initialize(spec.build())
            }.generateKeyPair()
        }
        val forte = Build.VERSION.SDK_INT >= 28 &&
            contexto.packageManager.hasSystemFeature(PackageManager.FEATURE_STRONGBOX_KEYSTORE)
        try {
            gera(forte)
        } catch (e: Exception) {
            // A StrongBox that says it is there and then is not: the Keystore's own hardware instead.
            if (forte) gera(false) else throw e
        }
        return keystore().getCertificate(APELIDO).publicKey as ECPublicKey
    }

    private fun bytes32(n: BigInteger): ByteArray {
        val b = n.toByteArray()
        return when {
            b.size == 32 -> b
            b.size > 32 -> b.copyOfRange(b.size - 32, b.size)
            else -> ByteArray(32 - b.size) + b
        }
    }

    /** The public point, uncompressed (`04 || x || y`). */
    fun ponto(contexto: Context): ByteArray {
        val k = publica(contexto)
        return byteArrayOf(4) + bytes32(k.w.affineX) + bytes32(k.w.affineY)
    }

    /** `SHA256withECDSA` of the data, in DER. */
    fun assina(contexto: Context, dados: ByteArray): ByteArray {
        publica(contexto)
        val privada = keystore().getKey(APELIDO, null) as PrivateKey
        return Signature.getInstance("SHA256withECDSA").run {
            initSign(privada)
            update(dados)
            sign()
        }
    }

    /** The key that seals the password of a computer whose sshd takes only a password: AES-256-GCM, made the first
     *  time it is asked for, in the Keystore and never out of it (nor in a backup). */
    private fun cofre(): SecretKey {
        (keystore().getKey(APELIDO_DO_COFRE, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(APELIDO_DO_COFRE, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }

    /** The data sealed: the IV the Keystore chose (12 bytes), then the ciphertext with its tag. */
    fun sela(dados: ByteArray): ByteArray {
        val cifra = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, cofre()) }
        return cifra.iv + cifra.doFinal(dados)
    }

    /** What `sela` sealed. */
    fun abre(selado: ByteArray): ByteArray {
        val cifra = Cipher.getInstance("AES/GCM/NoPadding").apply {
            init(Cipher.DECRYPT_MODE, cofre(), GCMParameterSpec(128, selado, 0, 12))
        }
        return cifra.doFinal(selado, 12, selado.size - 12)
    }
}
