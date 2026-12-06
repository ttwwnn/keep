package br.ttwwnn.keep

import android.app.Activity
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.PersistableBundle
import android.provider.OpenableColumns
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanIntentResult
import com.journeyapps.barcodescanner.ScanOptions
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.math.BigInteger
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.util.UUID

@InvokeArg
class DadosArgs {
    lateinit var dados: String
}

@InvokeArg
class ProtegeArgs {
    var sim: Boolean = false
}

@InvokeArg
class TextoArgs {
    lateinit var texto: String
}

/**
 * The device's side of the app (src-tauri/src/aparelho.rs): its SSH key in the Android Keystore, the camera reading
 * a pairing QR, the screen kept out of captures, the clipboard, and the file picker. Nothing here writes a log: no
 * key, no signature, no code, nothing copied, no file's name.
 */
/** The largest file sent to a computer, as the core says (nucleo/src/envio.rs, `LIMITE`). */
private const val LIMITE = 100L shl 20

@TauriPlugin
class AparelhoPlugin(private val activity: Activity) : Plugin(activity) {
    private val apelido = "keep-aparelho"

    private fun keystore(): KeyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    /** The key, made the first time it is asked for: P-256, for signing only, in StrongBox where there is one. Its
     *  private half never leaves the Keystore, and the Keystore is never in a backup. */
    private fun publica(): ECPublicKey {
        keystore().getCertificate(apelido)?.let { return it.publicKey as ECPublicKey }
        fun gera(forte: Boolean) {
            val spec = KeyGenParameterSpec.Builder(apelido, KeyProperties.PURPOSE_SIGN)
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)
            if (forte && Build.VERSION.SDK_INT >= 28) spec.setIsStrongBoxBacked(true)
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").apply {
                initialize(spec.build())
            }.generateKeyPair()
        }
        val forte = Build.VERSION.SDK_INT >= 28 &&
            activity.packageManager.hasSystemFeature(PackageManager.FEATURE_STRONGBOX_KEYSTORE)
        try {
            gera(forte)
        } catch (e: Exception) {
            // A StrongBox that says it is there and then is not: the Keystore's own hardware instead.
            if (forte) gera(false) else throw e
        }
        return keystore().getCertificate(apelido).publicKey as ECPublicKey
    }

    private fun bytes32(n: BigInteger): ByteArray {
        val b = n.toByteArray()
        return when {
            b.size == 32 -> b
            b.size > 32 -> b.copyOfRange(b.size - 32, b.size)
            else -> ByteArray(32 - b.size) + b
        }
    }

    /** The public point, uncompressed (`04 || x || y`), and the device's name for the key's comment. */
    @Command
    fun chave(invoke: Invoke) {
        try {
            val k = publica()
            val ponto = byteArrayOf(4) + bytes32(k.w.affineX) + bytes32(k.w.affineY)
            invoke.resolve(JSObject().apply {
                put("ponto", Base64.encodeToString(ponto, Base64.NO_WRAP))
                put("modelo", "${Build.MANUFACTURER} ${Build.MODEL}")
            })
        } catch (e: Exception) {
            invoke.reject("a chave deste aparelho não abriu (${e.javaClass.simpleName})")
        }
    }

    /** `SHA256withECDSA` of the data, in DER. */
    @Command
    fun assina(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(DadosArgs::class.java)
            publica()
            val privada = keystore().getKey(apelido, null) as PrivateKey
            val assinatura = Signature.getInstance("SHA256withECDSA").run {
                initSign(privada)
                update(Base64.decode(args.dados, Base64.NO_WRAP))
                sign()
            }
            invoke.resolve(JSObject().put("assinatura", Base64.encodeToString(assinatura, Base64.NO_WRAP)))
        } catch (e: Exception) {
            invoke.reject("o aparelho não assinou (${e.javaClass.simpleName})")
        }
    }

    /** The camera, until it reads a QR or the person goes back. ZXing, in the app: no Google service sees it. */
    @Command
    fun escaneia(invoke: Invoke) {
        val opcoes = ScanOptions()
            .setDesiredBarcodeFormats(ScanOptions.QR_CODE)
            .setPrompt("Aponte para o QR que o keep host parear mostra")
            .setBeepEnabled(false)
            .setOrientationLocked(false)
        // The command comes on a thread of the Rust side; an activity is started from the UI's.
        activity.runOnUiThread {
            startActivityForResult(invoke, ScanContract().createIntent(activity, opcoes), "escaneado")
        }
    }

    @ActivityCallback
    fun escaneado(invoke: Invoke, resultado: ActivityResult) {
        val texto = ScanIntentResult.parseActivityResult(resultado.resultCode, resultado.data).contents
        if (texto == null) invoke.reject("cancelado") else invoke.resolve(JSObject().put("texto", texto))
    }

    /** The window kept out of screenshots, recordings and the recents while there is a secret on it, or let back. */
    @Command
    fun protege(invoke: Invoke) {
        val args = invoke.parseArgs(ProtegeArgs::class.java)
        activity.runOnUiThread {
            if (args.sim) {
                activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            } else {
                activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            }
            invoke.resolve()
        }
    }

    /** Text into Android's clipboard, marked sensitive: what a terminal shows can be a secret, and the system's
     *  preview of what was copied then leaves it out. */
    @Command
    fun copia(invoke: Invoke) {
        val args = invoke.parseArgs(TextoArgs::class.java)
        activity.runOnUiThread {
            val clip = ClipData.newPlainText("Keep", args.texto)
            clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
            activity.getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
            invoke.resolve()
        }
    }

    /** What the clipboard holds, as text; empty when it holds none. Android lets only the app in front read it. */
    @Command
    fun cola(invoke: Invoke) {
        activity.runOnUiThread {
            val clip = activity.getSystemService(ClipboardManager::class.java).primaryClip
            val texto = if (clip != null && clip.itemCount > 0) clip.getItemAt(0).coerceToText(activity).toString() else ""
            invoke.resolve(JSObject().put("texto", texto))
        }
    }

    /** Where the picker's copies wait to be sent (the Rust side reads them from there, and deletes each one sent). */
    private fun anexos() = File(activity.cacheDir, "anexos")

    /** A file of any kind, chosen with Android's picker (no permission to read the phone's storage is asked for),
     *  copied into the app's cache: the picker's grant lasts only while the app holds the document. */
    @Command
    fun escolheArquivo(invoke: Invoke) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
        activity.runOnUiThread { startActivityForResult(invoke, intent, "arquivoEscolhido") }
    }

    @ActivityCallback
    fun arquivoEscolhido(invoke: Invoke, resultado: ActivityResult) {
        val uri = resultado.data?.data
        if (resultado.resultCode != Activity.RESULT_OK || uri == null) {
            invoke.reject("cancelado")
            return
        }
        // Off the UI thread: a video takes seconds to copy.
        Thread {
            val copia = File(anexos(), UUID.randomUUID().toString())
            try {
                var nome = "arquivo"
                activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst() && !c.isNull(0)) nome = c.getString(0)
                }
                anexos().mkdirs()
                val copiados = activity.contentResolver.openInputStream(uri)?.use { entrada ->
                    copia.outputStream().use { saida -> copiaAte(entrada, saida, LIMITE + 1) }
                } ?: throw IllegalStateException("sem conteúdo")
                if (copiados > LIMITE) {
                    copia.delete()
                    invoke.reject("o arquivo passa de ${LIMITE shr 20} MB, o limite")
                    return@Thread
                }
                invoke.resolve(JSObject().apply {
                    put("caminho", copia.absolutePath)
                    put("nome", nome)
                    put("tamanho", copiados)
                })
            } catch (e: Exception) {
                // What was copied before it failed (a document from the cloud that dropped, a full disk) goes now.
                copia.delete()
                invoke.reject("o arquivo não abriu (${e.javaClass.simpleName})")
            }
        }.start()
    }

    /** Copies at most `ate` bytes: how many it copied. */
    private fun copiaAte(entrada: InputStream, saida: OutputStream, ate: Long): Long {
        val buf = ByteArray(64 * 1024)
        var total = 0L
        while (total < ate) {
            val n = entrada.read(buf)
            if (n < 0) break
            saida.write(buf, 0, n)
            total += n
        }
        return total
    }

    override fun load(webView: WebView) {
        super.load(webView)
        // Copies left by an app that ended mid-send: nothing is being sent yet.
        Thread { anexos().deleteRecursively() }.start()
        // What a tab showed is not left in the recents' thumbnail.
        if (Build.VERSION.SDK_INT >= 33) activity.runOnUiThread { activity.setRecentsScreenshotEnabled(false) }
    }
}
