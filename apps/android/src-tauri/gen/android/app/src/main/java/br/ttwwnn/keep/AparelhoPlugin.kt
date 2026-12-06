package br.ttwwnn.keep

import android.Manifest
import android.app.Activity
import android.app.PendingIntent
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.PersistableBundle
import android.provider.OpenableColumns
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import app.tauri.PermissionState
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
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

@InvokeArg
class LigaArgs {
    var liga: Boolean = false
}

@InvokeArg
class AvisoArgs {
    lateinit var computador: String
    lateinit var nomeDoComputador: String
    lateinit var workspace: String
    var aba: Int = 0
    lateinit var titulo: String
    lateinit var texto: String
}

/**
 * The device's side of the app (src-tauri/src/aparelho.rs): its SSH key in the Android Keystore, the camera reading
 * a pairing QR, the screen kept out of captures, the clipboard, the file picker, and the notifications of the tabs
 * with the service that keeps the app alive for them (VigiaServico.kt). Nothing here writes a log: no key, no
 * signature, no code, nothing copied, no file's name, no tab's.
 */
/** The largest file sent to a computer, as the core says (nucleo/src/envio.rs, `LIMITE`). */
private const val LIMITE = 100L shl 20

@TauriPlugin(permissions = [Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "avisos")])
class AparelhoPlugin(private val activity: Activity) : Plugin(activity) {
    private val apelido = "keep-aparelho"
    private var pagina: WebView? = null

    /** A tab a tapped notification opens, kept until the page asks for it (`abertura`). */
    private var pendente: JSObject? = null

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

    // ------------------------------------------------------------------------------------------- notifications

    /** Android's permission to notify, asked when the person turns the notifications on: Android 13 and later ask
     *  the person; before, it comes with the install, and the person can still turn the app's notifications off. */
    @Command
    fun pedeAvisos(invoke: Invoke) {
        if (Build.VERSION.SDK_INT < 33 || getPermissionState("avisos") == PermissionState.GRANTED) {
            val permitido = NotificationManagerCompat.from(activity).areNotificationsEnabled()
            invoke.resolve(JSObject().put("permitido", permitido))
        } else {
            requestPermissionForAlias("avisos", invoke, "avisosRespondidos")
        }
    }

    @PermissionCallback
    fun avisosRespondidos(invoke: Invoke) {
        invoke.resolve(JSObject().put("permitido", getPermissionState("avisos") == PermissionState.GRANTED))
    }

    /** The foreground service that keeps the app alive for the notifications (VigiaServico.kt), on or off. */
    @Command
    fun servico(invoke: Invoke) {
        val args = invoke.parseArgs(LigaArgs::class.java)
        val intent = Intent(activity, VigiaServico::class.java)
        try {
            if (args.liga) ContextCompat.startForegroundService(activity, intent) else activity.stopService(intent)
            // Said now, not when the service gets to it: the watching asks at once whether it may go on.
            VigiaServico.ligado = args.liga
            invoke.resolve()
        } catch (e: Exception) {
            // Android 12 and later refuse it to an app out of sight.
            invoke.reject("os avisos não ligaram (${e.javaClass.simpleName})")
        }
    }

    /** Whether the notices are on, and whether the app is in front: the tab on its screen then has no news. */
    @Command
    fun vigiando(invoke: Invoke) {
        val frente = (activity as? LifecycleOwner)?.lifecycle?.currentState?.isAtLeast(Lifecycle.State.RESUMED) == true
        invoke.resolve(JSObject().put("ligado", VigiaServico.ligado).put("frente", frente))
    }

    /** News in a tab: its name, the computer's, and what kind of thing happened, never what the tab says. One per
     *  tab, the next replacing it; on the lock screen only that a tab has news, unless the person lets the system
     *  show more. Tapped, it opens the tab. */
    @Command
    fun avisa(invoke: Invoke) {
        val a = invoke.parseArgs(AvisoArgs::class.java)
        val contexto = activity.applicationContext
        val permitido = Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(contexto, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        if (!permitido) {
            invoke.resolve()
            return
        }
        Avisos.canais(contexto)
        val abre = Intent(contexto, MainActivity::class.java)
            .setAction(Avisos.ABRE)
            // Each tab's intent its own: the data tells them apart, so that one's does not take another's extras.
            .setData(
                Uri.Builder().scheme("keep").authority("aba")
                    .appendPath(a.computador).appendPath(a.workspace).appendPath(a.aba.toString()).build()
            )
            .putExtra("computador", a.computador)
            .putExtra("workspace", a.workspace)
            .putExtra("aba", a.aba)
            .putExtra("nome", a.titulo)
            .putExtra("senha", Avisos.senha(contexto))
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val toque = PendingIntent.getActivity(
            contexto, 0, abre, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val publica = NotificationCompat.Builder(contexto, Avisos.CANAL_ABAS)
            .setSmallIcon(R.drawable.ic_aviso)
            .setContentTitle("Keep")
            .setContentText("Uma aba tem novidade.")
            .build()
        val aviso = NotificationCompat.Builder(contexto, Avisos.CANAL_ABAS)
            .setSmallIcon(R.drawable.ic_aviso)
            .setContentTitle(a.titulo)
            .setContentText(a.texto)
            .setSubText(a.nomeDoComputador)
            .setContentIntent(toque)
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(publica)
            .build()
        NotificationManagerCompat.from(contexto).notify("${a.computador}/${a.workspace}", a.aba, aviso)
        invoke.resolve()
    }

    /** The tab a tapped notification's intent opens; none for an intent of another kind, or without this install's
     *  secret. */
    private fun abaDe(intent: Intent?): JSObject? {
        if (intent?.action != Avisos.ABRE || intent.getStringExtra("senha") != Avisos.senha(activity)) return null
        val computador = intent.getStringExtra("computador") ?: return null
        val workspace = intent.getStringExtra("workspace") ?: return null
        return JSObject().apply {
            put("computador", computador)
            put("workspace", workspace)
            put("aba", intent.getIntExtra("aba", 0))
            put("nome", intent.getStringExtra("nome") ?: "")
        }
    }

    /** A notification tapped with the app running: the page is told at once (`keep-abre`), or asks for it later. */
    override fun onNewIntent(intent: Intent) {
        // Kept until the page asks for it (abertura): told now, a page still loading has no one listening yet, and
        // asks once it is up.
        pendente = abaDe(intent) ?: return
        pagina?.let { p -> p.post { p.evaluateJavascript("window.dispatchEvent(new Event('keep-abre'))", null) } }
    }

    /** The tab of the notification that started the app, or of the last one tapped since; once. */
    @Command
    fun abertura(invoke: Invoke) {
        activity.runOnUiThread {
            val aba = pendente ?: abaDe(activity.intent)
            pendente = null
            if (activity.intent?.action == Avisos.ABRE) activity.intent = Intent(activity, MainActivity::class.java)
            invoke.resolve(JSObject().put("aba", aba))
        }
    }

    /**
     * The activity gone (the app taken out of the recents, or ended by Android) takes the notices with it, until the
     * app opens again: without one, the app can neither ask Android anything nor post (wry runs every call on an
     * activity), and the service would hold the CPU for nothing. Not when it is only made again for a change of
     * configuration; back on the first screen leaves it (MainActivity).
     */
    override fun onDestroy(activity: AppCompatActivity) {
        if (activity.isChangingConfigurations) return
        VigiaServico.ligado = false
        activity.stopService(Intent(activity, VigiaServico::class.java))
    }

    override fun load(webView: WebView) {
        super.load(webView)
        pagina = webView
        // Copies left by an app that ended mid-send: nothing is being sent yet.
        Thread { anexos().deleteRecursively() }.start()
        // What a tab showed is not left in the recents' thumbnail.
        if (Build.VERSION.SDK_INT >= 33) activity.runOnUiThread { activity.setRecentsScreenshotEnabled(false) }
    }
}
