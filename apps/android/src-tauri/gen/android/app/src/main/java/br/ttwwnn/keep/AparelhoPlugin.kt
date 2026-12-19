package br.ttwwnn.keep

import android.Manifest
import android.accessibilityservice.AccessibilityServiceInfo
import android.app.Activity
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.location.LocationManager
import android.net.Uri
import android.os.Build
import android.os.PersistableBundle
import android.provider.OpenableColumns
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.KeyProtection
import android.util.Base64
import android.view.WindowManager
import android.view.accessibility.AccessibilityManager
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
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
import app.tauri.plugin.JSArray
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
import java.security.SecureRandom
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.util.UUID
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

@InvokeArg
class DadosArgs {
    lateinit var dados: String
}

@InvokeArg
class LinkArgs {
    lateinit var url: String
}

@InvokeArg
class AtualizaArgs {
    var baixa: Boolean = false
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
class AcordaArgs {
    var ms: Long = 0
}

@InvokeArg
class AbaDoAtalho {
    lateinit var computador: String
    lateinit var workspace: String
    var aba: Int = 0
    var nome: String = ""
}

@InvokeArg
class AtalhosArgs {
    var abas: Array<AbaDoAtalho> = emptyArray()
}

@InvokeArg
class AvisoArgs {
    lateinit var computador: String
    lateinit var nomeDoComputador: String
    lateinit var workspace: String
    var aba: Int = 0
    lateinit var titulo: String
    lateinit var texto: String
    /** A question waits on the person: "Responder" opens its sheet in the app, over the list. */
    var pergunta: Boolean = false
}

@InvokeArg
class SenhaArgs {
    lateinit var computador: String
    lateinit var nomeDoComputador: String
    lateinit var pedido: String
    /** The tab, as the computer's list names it; none for a program outside the tabs (no 15 minutes then). */
    var aba: String? = null
    lateinit var senha: String
    lateinit var comando: String
}

@InvokeArg
class CancelaAvisoArgs {
    lateinit var computador: String
    lateinit var workspace: String
    var aba = 0
}

@InvokeArg
class CancelaSenhaArgs {
    lateinit var computador: String
    lateinit var pedido: String
}

/**
 * The device's side of the app (src-tauri/src/aparelho.rs): its SSH key in the Android Keystore, the camera reading
 * a pairing QR, the screen kept out of captures, the clipboard, the file picker, and the notifications of the tabs
 * with the service that keeps the app alive for them (VigiaServico.kt). Nothing here writes a log: no key, no
 * signature, no code, nothing copied, no file's name, no tab's.
 */
/** The largest file sent to a computer, as the core says (nucleo/src/envio.rs, `LIMITE`). */
private const val LIMITE = 100L shl 20

@InvokeArg
class CaminhoArgs {
    lateinit var caminho: String
}

@InvokeArg
class QualArgs {
    lateinit var qual: String
}

@InvokeArg
class PrivadosArgs {
    var privados: Array<String> = emptyArray()
}

@InvokeArg
class ChaveDoControleArgs {
    lateinit var chave: String
    /** The computer it was given to: its id in the app's list, and its name. */
    lateinit var computador: String
    lateinit var nome: String
}

@TauriPlugin(
    permissions = [
        Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "avisos"),
        // The QR reader's library asks for the camera in the manifest, so the system's camera app takes a photo for
        // this one only once the person allowed it.
        Permission(strings = [Manifest.permission.CAMERA], alias = "camera"),
        // The Wi-Fi's name, which Android tells only with the precise location: the control opens only on the
        // person's private ones (ControleServico.kt).
        Permission(strings = [Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION], alias = "localizacao"),
    ]
)
class AparelhoPlugin(private val activity: Activity) : Plugin(activity) {
    private val apelido = "keep-aparelho"
    private val apelidoDoCofre = "keep-senhas"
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

    /** The key that seals the password of a computer whose sshd takes only a password: AES-256-GCM, made the first
     *  time it is asked for, in the Keystore and never out of it (nor in a backup). */
    private fun cofre(): SecretKey {
        (keystore().getKey(apelidoDoCofre, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(apelidoDoCofre, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }

    /** The data sealed: the IV the Keystore chose (12 bytes), then the ciphertext with its tag. */
    @Command
    fun sela(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(DadosArgs::class.java)
            val cifra = Cipher.getInstance("AES/GCM/NoPadding").apply { init(Cipher.ENCRYPT_MODE, cofre()) }
            val selado = cifra.iv + cifra.doFinal(Base64.decode(args.dados, Base64.NO_WRAP))
            invoke.resolve(JSObject().put("dados", Base64.encodeToString(selado, Base64.NO_WRAP)))
        } catch (e: Exception) {
            invoke.reject("o aparelho não guardou a senha (${e.javaClass.simpleName})")
        }
    }

    /** What `sela` sealed. */
    @Command
    fun abre(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(DadosArgs::class.java)
            val selado = Base64.decode(args.dados, Base64.NO_WRAP)
            val cifra = Cipher.getInstance("AES/GCM/NoPadding").apply {
                init(Cipher.DECRYPT_MODE, cofre(), GCMParameterSpec(128, selado, 0, 12))
            }
            val dados = cifra.doFinal(selado, 12, selado.size - 12)
            invoke.resolve(JSObject().put("dados", Base64.encodeToString(dados, Base64.NO_WRAP)))
        } catch (e: Exception) {
            invoke.reject("o aparelho não abriu a senha guardada (${e.javaClass.simpleName})")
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

    /** What the clipboard holds: text (empty when it holds none), or the images copied (a screenshot, a photo), copied
     *  with what goes to a computer. Android lets only the app in front read it. */
    @Command
    fun cola(invoke: Invoke) {
        activity.runOnUiThread {
            val clip = activity.getSystemService(ClipboardManager::class.java).primaryClip
            val itens = if (clip == null) emptyList() else (0 until clip.itemCount).map { clip.getItemAt(it) }
            // Of another app's, lent to this one by the paste: never a path of the phone's, which another app may name.
            val imagens = if (clip?.description?.hasMimeType("image/*") != true) emptyList()
            else itens.mapNotNull { it.uri }.filter { it.scheme == "content" }
            if (imagens.isEmpty()) {
                val texto = itens.firstOrNull()?.coerceToText(activity)?.toString() ?: ""
                invoke.resolve(JSObject().put("texto", texto).put("arquivos", app.tauri.plugin.JSArray()))
            } else entregaCopias(invoke, imagens)
        }
    }

    /** The documents at `uris` copied (`copiaParaAnexos`) and handed to the page. Off the UI thread: a video takes
     *  seconds to copy. */
    private fun entregaCopias(invoke: Invoke, uris: List<Uri>) {
        Thread {
            try {
                val copias = app.tauri.plugin.JSArray(uris.map { copiaParaAnexos(it) })
                invoke.resolve(JSObject().put("texto", "").put("arquivos", copias))
            } catch (e: Exception) {
                invoke.reject(e.message ?: "o arquivo não abriu")
            }
        }.start()
    }

    /** Where the picker's copies wait to be sent (the Rust side reads them from there, and deletes each one sent). */
    private fun anexos() = File(activity.cacheDir, "anexos")

    /** Files of any kind, one or several, chosen with Android's picker (no permission to read the phone's storage is
     *  asked for), copied into the app's cache: the picker's grant lasts only while the app holds the document. */
    @Command
    fun escolheArquivos(invoke: Invoke) {
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        activity.runOnUiThread { startActivityForResult(invoke, intent, "arquivosEscolhidos") }
    }

    @ActivityCallback
    fun arquivosEscolhidos(invoke: Invoke, resultado: ActivityResult) {
        val dados = resultado.data
        val uris = buildList {
            dados?.clipData?.let { c -> for (i in 0 until c.itemCount) add(c.getItemAt(i).uri) }
            if (isEmpty()) dados?.data?.let { add(it) }
        }
        if (resultado.resultCode != Activity.RESULT_OK || uris.isEmpty()) {
            invoke.reject("cancelado")
            return
        }
        entregaCopias(invoke, uris)
    }

    /** The document at `uri` copied into the app's cache, where what goes to a computer waits: its path, its name and
     *  its size. What was copied before it failed (a document from the cloud that dropped, a full disk) goes. */
    private fun copiaParaAnexos(uri: Uri, nomeDado: String? = null): JSObject {
        val copia = File(anexos(), UUID.randomUUID().toString())
        try {
            var nome = nomeDado ?: "arquivo"
            if (nomeDado == null) {
                activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst() && !c.isNull(0)) nome = c.getString(0)
                }
            }
            // Without an extension, the computer's programs do not know an image for one (Claude Code, a path pasted).
            if ('.' !in nome) {
                val tipo = activity.contentResolver.getType(uri)
                android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(tipo)?.let { nome += ".$it" }
            }
            anexos().mkdirs()
            val copiados = activity.contentResolver.openInputStream(uri)?.use { entrada ->
                copia.outputStream().use { saida -> copiaAte(entrada, saida, LIMITE + 1) }
            } ?: throw IllegalStateException("sem conteúdo")
            if (copiados > LIMITE) throw IllegalStateException("o arquivo passa de ${LIMITE shr 20} MB, o limite")
            return JSObject().apply {
                put("caminho", copia.absolutePath)
                put("nome", nome)
                put("tamanho", copiados)
            }
        } catch (e: IllegalStateException) {
            copia.delete()
            throw e
        } catch (e: Exception) {
            copia.delete()
            throw IllegalStateException("o arquivo não abriu (${e.javaClass.simpleName})")
        }
    }

    /** Where the photo the camera app takes goes (FileProvider: res/xml/file_paths.xml), while it takes it. */
    private var foto: File? = null

    /** A photo taken now with the phone's camera app, in the app's cache with what goes to a computer. */
    @Command
    fun tiraFoto(invoke: Invoke) {
        if (getPermissionState("camera") != PermissionState.GRANTED) {
            requestPermissionForAlias("camera", invoke, "cameraPermitida")
            return
        }
        abreACamera(invoke)
    }

    @PermissionCallback
    fun cameraPermitida(invoke: Invoke) {
        if (getPermissionState("camera") == PermissionState.GRANTED) abreACamera(invoke)
        else invoke.reject("sem a permissão da câmera: libere em Ajustes > Apps > Keep > Permissões")
    }

    private fun abreACamera(invoke: Invoke) {
        anexos().mkdirs()
        val arquivo = File(anexos(), UUID.randomUUID().toString())
        foto = arquivo
        val uri = androidx.core.content.FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", arquivo)
        val intent = Intent(android.provider.MediaStore.ACTION_IMAGE_CAPTURE)
            .putExtra(android.provider.MediaStore.EXTRA_OUTPUT, uri)
            .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        activity.runOnUiThread {
            try {
                startActivityForResult(invoke, intent, "fotoTirada")
            } catch (e: android.content.ActivityNotFoundException) {
                arquivo.delete()
                invoke.reject("este celular não tem um app de câmera")
            }
        }
    }

    @ActivityCallback
    fun fotoTirada(invoke: Invoke, resultado: ActivityResult) {
        val arquivo = foto
        foto = null
        if (resultado.resultCode != Activity.RESULT_OK || arquivo == null || arquivo.length() == 0L) {
            arquivo?.delete()
            invoke.reject("cancelado")
            return
        }
        val nome = "foto-" + java.text.SimpleDateFormat("yyyyMMdd-HHmmss", java.util.Locale.ROOT).format(java.util.Date()) + ".jpg"
        invoke.resolve(JSObject().apply {
            put("caminho", arquivo.absolutePath)
            put("nome", nome)
            put("tamanho", arquivo.length())
        })
    }

    /** What another app shared with this one ("Compartilhar"), copied into the cache with what goes to a computer, kept
     *  until the page asks for it (`compartilhados`). */
    private val recebidos = mutableListOf<JSObject>()

    private fun compartilhou(intent: Intent?) = intent?.action == Intent.ACTION_SEND || intent?.action == Intent.ACTION_SEND_MULTIPLE

    /** The files of a share copied, and the page told (`keep-compartilha`). Off the UI thread. */
    private fun recebe(intent: Intent) {
        val uris = buildList {
            @Suppress("DEPRECATION")
            if (intent.action == Intent.ACTION_SEND) (intent.getParcelableExtra(Intent.EXTRA_STREAM) as? Uri)?.let { add(it) }
            @Suppress("DEPRECATION")
            if (intent.action == Intent.ACTION_SEND_MULTIPLE) intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.let { addAll(it) }
        }
        val lidos = uris.map { u -> runCatching { copiaParaAnexos(u) } }
        val copiados = lidos.mapNotNull { it.getOrNull() }
        // One that could not be read is said, not dropped: the person shared it and waits for it.
        val falha = lidos.firstNotNullOfOrNull { it.exceptionOrNull() }
        if (uris.isEmpty()) naoLido = "o app não mandou um arquivo (só texto não vai para o computador)"
        else if (falha != null) naoLido = "${lidos.count { it.isFailure }} não se leu: ${falha.message ?: falha.javaClass.simpleName}"
        synchronized(recebidos) { recebidos.addAll(copiados) }
        pagina?.let { p -> p.post { p.evaluateJavascript("window.dispatchEvent(new Event('keep-compartilha'))", null) } }
    }

    /** Why the last share could not all be read, until the page asks. */
    private var naoLido: String? = null

    /** The files shared with the app since the page last asked, once, and why any of them could not be read. */
    @Command
    fun compartilhados(invoke: Invoke) {
        val lista = synchronized(recebidos) { recebidos.toList().also { recebidos.clear() } }
        val erro = naoLido
        naoLido = null
        invoke.resolve(JSObject().put("arquivos", app.tauri.plugin.JSArray(lista)).put("erro", erro))
    }

    /** A file brought from a computer (src-tauri/src/lib.rs, `baixa_arquivo`, in the cache) opened by the app the
     *  person picks, or shared with one: the system's chooser, the file lent for reading only. */
    @Command
    fun abreArquivo(invoke: Invoke) = entrega(invoke, Intent.ACTION_VIEW)

    @Command
    fun compartilhaArquivo(invoke: Invoke) = entrega(invoke, Intent.ACTION_SEND)

    private fun entrega(invoke: Invoke, acao: String) {
        val args = invoke.parseArgs(CaminhoArgs::class.java)
        val arquivo = File(args.caminho)
        if (arquivo.parentFile?.canonicalFile != baixados().canonicalFile || !arquivo.isFile) {
            invoke.reject("esse arquivo não veio do computador")
            return
        }
        val uri = androidx.core.content.FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", arquivo)
        val ext = arquivo.name.substringAfterLast('.', "").lowercase()
        val tipo = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
        val intent = Intent(acao).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        if (acao == Intent.ACTION_VIEW) intent.setDataAndType(uri, tipo) else intent.setType(tipo).putExtra(Intent.EXTRA_STREAM, uri)
        activity.runOnUiThread {
            try {
                activity.startActivity(Intent.createChooser(intent, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
                invoke.resolve()
            } catch (e: android.content.ActivityNotFoundException) {
                invoke.reject("nenhum app deste celular abre esse arquivo")
            }
        }
    }

    /** An address of the web in the browser Android has for it, in its own task: never in the app's page. Only http
     *  and https: a program on the computer chooses what a link of the terminal points at. */
    @Command
    fun abreLink(invoke: Invoke) {
        val uri = Uri.parse(invoke.parseArgs(LinkArgs::class.java).url)
        if (uri.scheme?.lowercase() !in setOf("http", "https")) {
            invoke.reject("só um link da web abre no navegador")
            return
        }
        val intent = Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        activity.runOnUiThread {
            try {
                activity.startActivity(intent)
                invoke.resolve()
            } catch (e: android.content.ActivityNotFoundException) {
                invoke.reject("nenhum navegador deste celular abre esse link")
            }
        }
    }

    private fun abreNaWeb(url: String) = (java.net.URL(url).openConnection() as java.net.HttpURLConnection).apply {
        connectTimeout = 15_000
        readTimeout = 30_000
        setRequestProperty("User-Agent", "Keep-Android")
        if (responseCode != 200) throw java.io.IOException("o GitHub respondeu $responseCode")
    }

    /** The version here and the newest one on the project's Releases (`nova`, null when this is it). With `baixa`, that
     *  APK is also fetched, checked against the SHA-256 GitHub gives for it, and handed to Android's installer, which
     *  asks the person and refuses an APK signed with another key. */
    @Command
    fun atualiza(invoke: Invoke) {
        val baixa = invoke.parseArgs(AtualizaArgs::class.java).baixa
        Thread {
            try {
                val atual = activity.packageManager.getPackageInfo(activity.packageName, 0).versionName ?: "0.0.0"
                val numero = { v: String -> v.split('.').fold(0L) { n, p -> n * 100_000 + p.toLong() } }
                val lista = org.json.JSONArray(
                    abreNaWeb("https://api.github.com/repos/ttwwnn/keep/releases?per_page=50").inputStream.bufferedReader().use { it.readText() },
                )
                val nome = Regex("""Keep-(\d+\.\d+\.\d+)\.apk""")
                val apk = (0 until lista.length()).map { lista.getJSONObject(it) }
                    .filter { it.getString("tag_name").startsWith("android-v") }
                    .flatMap { r -> r.getJSONArray("assets").let { a -> (0 until a.length()).map(a::getJSONObject) } }
                    .mapNotNull { a -> nome.matchEntire(a.getString("name"))?.let { it.groupValues[1] to a } }
                    .maxByOrNull { numero(it.first) }
                    ?.takeIf { numero(it.first) > numero(atual) }
                if (apk != null && baixa) instala(apk.second)
                invoke.resolve(JSObject().put("atual", atual).put("nova", apk?.first))
            } catch (e: Exception) {
                invoke.reject("Não deu para atualizar: ${e.message ?: e.javaClass.simpleName}")
            }
        }.start()
    }

    private fun instala(asset: org.json.JSONObject) {
        val arquivo = File(baixados().apply { mkdirs() }, "Keep.apk")
        abreNaWeb(asset.getString("browser_download_url")).inputStream.use { de ->
            arquivo.outputStream().use { copiaAte(de, it, 200L shl 20) }
        }
        val soma = java.security.MessageDigest.getInstance("SHA-256")
        arquivo.forEachBlock { bloco, n -> soma.update(bloco, 0, n) }
        if (asset.optString("digest") != "sha256:" + soma.digest().joinToString("") { "%02x".format(it) }) {
            arquivo.delete()
            throw java.io.IOException("o arquivo chegou diferente do publicado")
        }
        val uri = androidx.core.content.FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", arquivo)
        activity.startActivity(
            Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK),
        )
    }

    /** Where the files brought from a computer wait to be opened or shared. */
    private fun baixados() = File(activity.cacheDir, "baixados")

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
        if (Build.VERSION.SDK_INT >= 30) ControleServico.reavaliaJa()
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

    /** The CPU awake for the watching for `ms` (VigiaServico.kt, Acordado): a line from a computer being read, or the
     *  next look at one whose `keep` does not tell by itself. */
    @Command
    fun acorda(invoke: Invoke) {
        Acordado.por(activity.applicationContext, invoke.parseArgs(AcordaArgs::class.java).ms)
        invoke.resolve()
    }

    /** Whether the service's fixed notification shows (VigiaServico.kt): its channel is born off, but Android may raise
     *  a channel a foreground service posts in; one the person turns off stays off. */
    @Command
    fun avisoFixo(invoke: Invoke) {
        val canal = if (Build.VERSION.SDK_INT >= 26) {
            activity.getSystemService(NotificationManager::class.java).getNotificationChannel(Avisos.CANAL_VIGIA)
        } else null
        val visivel = canal != null && canal.importance != NotificationManager.IMPORTANCE_NONE &&
            NotificationManagerCompat.from(activity).areNotificationsEnabled()
        invoke.resolve(JSObject().put("visivel", visivel))
    }

    /** Whether the notices are on, and whether the app is in front: the tab on its screen then has no news. */
    @Command
    fun vigiando(invoke: Invoke) {
        val frente = (activity as? LifecycleOwner)?.lifecycle?.currentState?.isAtLeast(Lifecycle.State.RESUMED) == true
        invoke.resolve(JSObject().put("ligado", VigiaServico.ligado).put("frente", frente))
    }

    /** News in a tab: its name, the computer's, and what kind of thing happened, never what the tab says. One per
     *  tab, the next replacing it; on the lock screen only that a tab has news, unless the person lets the system
     *  show more. Tapped, it opens the tab. A question also has "Responder", which opens its sheet in the app (the
     *  tab's screen and the options): nothing is approved from the notification, where what is asked is not seen. */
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
        val abre = abreAAba(a.computador, a.workspace, a.aba, a.titulo)
        val toque = PendingIntent.getActivity(
            contexto, 0, abre, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val responde = PendingIntent.getActivity(
            contexto, 0, abreAAba(a.computador, a.workspace, a.aba, a.titulo, responder = true),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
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
            .apply { if (a.pergunta) addAction(0, "Responder", responde) }
            .build()
        NotificationManagerCompat.from(contexto).notify("${a.computador}/${a.workspace}", a.aba, aviso)
        invoke.resolve()
    }

    /** The notification of a tab that no longer waits for the person, taken away. */
    @Command
    fun cancelaAviso(invoke: Invoke) {
        val a = invoke.parseArgs(CancelaAvisoArgs::class.java)
        NotificationManagerCompat.from(activity.applicationContext).cancel("${a.computador}/${a.workspace}", a.aba)
        invoke.resolve()
    }

    /** A use of a kept password asked on a computer (pedido de 13/12/2026): the tab, the password's name and the very
     *  command, with "Permitir uma vez", "Permitir 15 min nesta aba" (only for a tab) and "Negar". An answer opens the
     *  app, which signs it with this device's key and sends it there (folhaDaSenha.tsx); the lock screen shows only
     *  that a password is asked, without the answers, which wait for the phone to be unlocked. Tapped, the app shows
     *  it with the same answers. It goes after the computer's 2 minutes, and once answered here or there. */
    @Command
    fun avisaSenha(invoke: Invoke) {
        try {
            postaSenha(invoke.parseArgs(SenhaArgs::class.java))
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject("a notificação do pedido de senha não saiu (${e.javaClass.simpleName})")
        }
    }

    private fun postaSenha(a: SenhaArgs) {
        val contexto = activity.applicationContext
        val permitido = Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(contexto, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        if (!permitido) return
        Avisos.canais(contexto)
        fun abre(decisao: String?) = PendingIntent.getActivity(
            contexto, 0, abreASenha(a.computador, a.pedido, decisao),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        val quem = a.aba?.let { "A aba “$it” quer rodar:" } ?: "Um programa fora das abas do Keep quer rodar:"
        val publica = NotificationCompat.Builder(contexto, Avisos.CANAL_ABAS)
            .setSmallIcon(R.drawable.ic_aviso)
            .setContentTitle("Keep")
            .setContentText("Um pedido de senha espera você.")
            .build()
        val aviso = NotificationCompat.Builder(contexto, Avisos.CANAL_ABAS)
            .setSmallIcon(R.drawable.ic_aviso)
            .setContentTitle("Usar a senha “${a.senha}”?")
            .setContentText("$quem ${a.comando}")
            .setStyle(
                NotificationCompat.BigTextStyle().bigText(
                    "$quem\n${a.comando}\n\nO Keep entrega a senha só a este comando, no computador; ela não vem ao " +
                        "celular. Sem resposta em 2 minutos, fica negado."
                )
            )
            .setSubText(a.nomeDoComputador)
            .setContentIntent(abre(null))
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            .setPublicVersion(publica)
            .setTimeoutAfter(120_000)
            .addAction(0, "Permitir uma vez", abre("uma"))
            .apply { if (a.aba != null) addAction(0, "Permitir 15 min nesta aba", abre("15min")) }
            .addAction(0, "Negar", abre("negar"))
            .build()
        NotificationManagerCompat.from(contexto).notify("senha/${a.computador}", a.pedido.hashCode(), aviso)
    }

    /** The notification of a use answered (here or on the computer) or out of time, taken away. */
    @Command
    fun cancelaSenha(invoke: Invoke) {
        val a = invoke.parseArgs(CancelaSenhaArgs::class.java)
        NotificationManagerCompat.from(activity.applicationContext).cancel("senha/${a.computador}", a.pedido.hashCode())
        invoke.resolve()
    }

    /** What a use of a password's notification opens: the request, and the answer chosen on it (none: the notification
     *  itself), with this install's secret, so that no other app's intent answers one. */
    private fun abreASenha(computador: String, pedido: String, decisao: String?): Intent =
        Intent(activity.applicationContext, MainActivity::class.java)
            .setAction(Avisos.ABRE)
            // Each answer's intent its own: the data tells them apart.
            .setData(
                Uri.Builder().scheme("keep").authority("senha")
                    .appendPath(computador).appendPath(pedido).appendPath(decisao ?: "ver").build()
            )
            .putExtra("computador", computador)
            .putExtra("pedido", pedido)
            .putExtra("decisao", decisao)
            .putExtra("senha", Avisos.senha(activity.applicationContext))
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)

    /** What opens a tab straight away, from a notification or the launcher's shortcut: this install's secret with it,
     *  so that no other app's intent opens one. With `responder`, the question's sheet instead of the tab. */
    private fun abreAAba(computador: String, workspace: String, aba: Int, nome: String, responder: Boolean = false): Intent =
        Intent(activity.applicationContext, MainActivity::class.java)
            .setAction(Avisos.ABRE)
            // Each tab's intent its own, and its "Responder" another: the data tells them apart, so that one's does not
            // take another's extras.
            .setData(
                Uri.Builder().scheme("keep").authority(if (responder) "responder" else "aba")
                    .appendPath(computador).appendPath(workspace).appendPath(aba.toString()).build()
            )
            .putExtra("computador", computador)
            .putExtra("workspace", workspace)
            .putExtra("aba", aba)
            .putExtra("nome", nome)
            .putExtra("responder", responder)
            .putExtra("senha", Avisos.senha(activity.applicationContext))
            .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)

    /** The launcher's shortcuts (a long press on Keep's icon): the tabs opened last, each straight to its tab as a
     *  tapped notification opens it; the phone's quick view of a tab, where the computer has a drop-down terminal. */
    @Command
    fun atalhos(invoke: Invoke) {
        val args = invoke.parseArgs(AtalhosArgs::class.java)
        val contexto = activity.applicationContext
        val cabem = ShortcutManagerCompat.getMaxShortcutCountPerActivity(contexto).coerceIn(0, 4)
        val lista = args.abas.take(cabem).map { a ->
            val nome = a.nome.ifBlank { "${a.workspace} ${a.aba}" }
            ShortcutInfoCompat.Builder(contexto, "${a.computador}/${a.workspace}/${a.aba}")
                .setShortLabel(nome.take(25))
                .setLongLabel("$nome · ${a.workspace}".take(45))
                .setIcon(IconCompat.createWithResource(contexto, R.mipmap.ic_launcher))
                .setIntent(abreAAba(a.computador, a.workspace, a.aba, nome))
                .build()
        }
        ShortcutManagerCompat.setDynamicShortcuts(contexto, lista)
        invoke.resolve()
    }

    /** The tab a tapped notification's intent opens; none for an intent of another kind, or without this install's
     *  secret. Its "Responder" takes the notification away, as a tap on it does: the question is being seen to. */
    private fun abaDe(intent: Intent?): JSObject? {
        if (intent?.action != Avisos.ABRE || intent.getStringExtra("senha") != Avisos.senha(activity)) return null
        val computador = intent.getStringExtra("computador") ?: return null
        intent.getStringExtra("pedido")?.let { pedido ->
            // A use of a password's: its notification goes once an answer on it, or itself, is tapped.
            NotificationManagerCompat.from(activity).cancel("senha/$computador", pedido.hashCode())
            return JSObject().apply {
                put("computador", computador)
                put("workspace", "")
                put("aba", 0)
                put("nome", "")
                put("pedido", pedido)
                intent.getStringExtra("decisao")?.let { put("decisao", it) }
            }
        }
        val workspace = intent.getStringExtra("workspace") ?: return null
        if (intent.getBooleanExtra("responder", false)) {
            NotificationManagerCompat.from(activity).cancel("$computador/$workspace", intent.getIntExtra("aba", 0))
        }
        return JSObject().apply {
            put("computador", computador)
            put("workspace", workspace)
            put("aba", intent.getIntExtra("aba", 0))
            put("nome", intent.getStringExtra("nome") ?: "")
            put("responder", intent.getBooleanExtra("responder", false))
        }
    }

    /** A notification tapped with the app running: the page is told at once (`keep-abre`), or asks for it later. */
    override fun onNewIntent(intent: Intent) {
        if (compartilhou(intent)) {
            Thread { recebe(intent) }.start()
            return
        }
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

    /** How much longer Tailscale may take to come up (Tailscale.kt). */
    @Command
    fun tailscaleSobe(invoke: Invoke) = invoke.resolve(JSObject().put("ms", Tailscale.sobe()))

    // ------------------------------------------------------------------------------------ the control by a computer

    private fun preferenciasDoControle() = activity.getSharedPreferences(PREFERENCIAS, Context.MODE_PRIVATE)

    private fun localizacaoPermitida() =
        ContextCompat.checkSelfPermission(activity, Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED

    /** Whether the person turned the control's service on in Android's settings (bound or about to be). */
    private fun controleNosAjustes(): Boolean {
        if (Build.VERSION.SDK_INT < 30) return false
        if (ControleServico.atual != null) return true
        val nosso = ComponentName(activity, ControleServico::class.java)
        val ligados = Settings.Secure.getString(activity.contentResolver, Settings.Secure.ENABLED_ACCESSIBILITY_SERVICES).orEmpty()
        return ligados.split(':').any { ComponentName.unflattenFromString(it) == nosso } ||
            activity.getSystemService(AccessibilityManager::class.java)
                .getEnabledAccessibilityServiceList(AccessibilityServiceInfo.FEEDBACK_ALL_MASK)
                .any { it.resolveInfo.serviceInfo.let { s -> s.packageName == nosso.packageName && s.name == nosso.className } }
    }

    /** The control (ControleServico.kt) as the app's screen shows it: whether Android has it on, whether the channel
     *  is open and why not, the computer it answers, the person's private Wi-Fi networks and the one the phone is on,
     *  and what it needs of the person (the precise location, the location on, the notifications, Tailscale). */
    @Command
    fun controle(invoke: Invoke) {
        val contexto = activity.applicationContext
        val disponivel = Build.VERSION.SDK_INT >= 30
        val e = if (disponivel) ControleServico.estado else null
        // Closed while the person is on this screen: maybe for what was just allowed in Android's settings.
        if (disponivel && e?.aberto == false) ControleServico.reavaliaJa()
        val prefs = preferenciasDoControle()
        val localizacaoLigada = Build.VERSION.SDK_INT < 28 ||
            contexto.getSystemService(LocationManager::class.java).isLocationEnabled
        wifisAgora(contexto) { wifis ->
            invoke.resolve(JSObject().apply {
                put("disponivel", disponivel)
                put("ligado", controleNosAjustes())
                put("aberto", e?.aberto == true)
                put("motivo", e?.motivo)
                put("endereco", e?.endereco)
                put("rede", e?.rede)
                put("chave", chaveDoControle() != null)
                put("computador", prefs.getString("computadorId", null))
                put("nomeDoComputador", prefs.getString("computador", null))
                put("privados", JSArray(privadosDoControle(contexto).sorted()))
                put("emWifi", wifis.isNotEmpty())
                put("wifi", wifis.firstOrNull())
                put("localizacao", localizacaoPermitida())
                put("localizacaoLigada", localizacaoLigada)
                put("avisos", avisosDoControle(contexto))
                put("tailscale", enderecoDaTailscale(contexto)?.hostAddress)
            })
        }
    }

    /** Android's permission to the precise location, for the Wi-Fi's name: whether it is given. */
    @Command
    fun pedeLocalizacao(invoke: Invoke) {
        if (localizacaoPermitida()) {
            invoke.resolve(JSObject().put("permitido", true))
        } else {
            requestPermissionForAlias("localizacao", invoke, "localizacaoRespondida")
        }
    }

    @PermissionCallback
    fun localizacaoRespondida(invoke: Invoke) {
        if (Build.VERSION.SDK_INT >= 30) ControleServico.reavaliaJa()
        invoke.resolve(JSObject().put("permitido", localizacaoPermitida()))
    }

    /** A page of Android's settings the control needs: its service's (the person turns it on there, and Android says
     *  what it allows), the location's, or this app's (the permissions, and the restricted settings of an app not
     *  installed from a store). */
    @Command
    fun abreAjustes(invoke: Invoke) {
        val qual = invoke.parseArgs(QualArgs::class.java).qual
        activity.runOnUiThread {
            try {
                when (qual) {
                    "acessibilidade" -> {
                        if (Build.VERSION.SDK_INT < 30) return@runOnUiThread invoke.reject("o controle precisa do Android 11")
                        val nosso = ComponentName(activity, ControleServico::class.java).flattenToString()
                        try {
                            activity.startActivity(
                                Intent("android.settings.ACCESSIBILITY_DETAILS_SETTINGS").putExtra(Intent.EXTRA_COMPONENT_NAME, nosso)
                            )
                        } catch (e: Exception) {
                            // One UI 8 refuses the details page to apps without OPEN_ACCESSIBILITY_DETAILS_SETTINGS (SecurityException).
                            activity.startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
                        }
                    }
                    "localizacao" -> activity.startActivity(Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS))
                    "avisoFixo" -> activity.startActivity(
                        Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                            .putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName)
                            .putExtra(Settings.EXTRA_CHANNEL_ID, Avisos.CANAL_VIGIA)
                    )
                    "app" -> activity.startActivity(
                        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${activity.packageName}"))
                    )
                    else -> return@runOnUiThread invoke.reject("“$qual” não é um ajuste do controle")
                }
                invoke.resolve()
            } catch (e: ActivityNotFoundException) {
                invoke.reject("os ajustes do Android não abriram")
            }
        }
    }

    /** The control off, as its notification's "Desligar" does: whether it was on. */
    @Command
    fun desligaControle(invoke: Invoke) {
        val estava = Build.VERSION.SDK_INT >= 30 && ControleServico.desliga()
        invoke.resolve(JSObject().put("desligado", estava))
    }

    /** The person's private Wi-Fi networks, where the channel may open, in the place of the ones before. */
    @Command
    fun privadosDoControle(invoke: Invoke) {
        val dados = invoke.parseArgs(PrivadosArgs::class.java).privados
        val nomes = dados.toSet()
        if (nomes.size > 50 || nomes.any { it.isEmpty() || it.toByteArray(Charsets.UTF_8).size > 32 }) {
            return invoke.reject("um nome de Wi-Fi veio errado")
        }
        preferenciasDoControle().edit().putStringSet("privados", nomes).apply()
        if (Build.VERSION.SDK_INT >= 30) ControleServico.reavaliaJa()
        invoke.resolve()
    }

    /** A new key for the control, with what the computer needs to reach this phone: its Tailscale address, the port
     *  and a name. Not kept here until the computer kept it (`guardaChaveDoControle`). */
    @Command
    fun novaChaveDoControle(invoke: Invoke) {
        val contexto = activity.applicationContext
        // A debug build without Tailscale (the emulator): the loopback, which only adb's forwarding reaches.
        val endereco = enderecoDaTailscale(contexto)?.hostAddress ?: if (BuildConfig.DEBUG) "127.0.0.1" else null
        if (endereco == null) return invoke.reject("a Tailscale deste celular está desligada: ligue-a e tente de novo")
        val chave = ByteArray(32).also { SecureRandom().nextBytes(it) }
        invoke.resolve(JSObject().apply {
            put("chave", Base64.encodeToString(chave, Base64.NO_WRAP))
            put("endereco", endereco)
            put("porta", Controle.PORTA)
            put("nome", "${Build.MANUFACTURER.replaceFirstChar { it.uppercase() }} ${Build.MODEL}")
        })
        chave.fill(0)
    }

    /** The key the computer kept, into the Keystore in the place of the last (whose computer loses the control), and
     *  never out of it again. */
    @Command
    fun guardaChaveDoControle(invoke: Invoke) {
        try {
            val a = invoke.parseArgs(ChaveDoControleArgs::class.java)
            val bytes = Base64.decode(a.chave, Base64.NO_WRAP)
            if (bytes.size != 32) return invoke.reject("a chave do controle veio errada")
            keystore().setEntry(
                APELIDO_DO_CONTROLE,
                KeyStore.SecretKeyEntry(SecretKeySpec(bytes, "HmacSHA256")),
                KeyProtection.Builder(KeyProperties.PURPOSE_SIGN).build(),
            )
            bytes.fill(0)
            preferenciasDoControle().edit().putString("computadorId", a.computador).putString("computador", a.nome).apply()
            if (Build.VERSION.SDK_INT >= 30) ControleServico.reavaliaJa()
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject("o aparelho não guardou a chave do controle (${e.javaClass.simpleName})")
        }
    }

    override fun load(webView: WebView) {
        super.load(webView)
        pagina = webView
        // Copies left by an app that ended mid-send: nothing is being sent yet. Then what a share that started the app
        // brought, into the folder just emptied.
        val inicio = activity.intent
        Thread {
            anexos().deleteRecursively()
            baixados().deleteRecursively()
            if (compartilhou(inicio)) recebe(inicio)
        }.start()
        // What a tab showed is not left in the recents' thumbnail.
        if (Build.VERSION.SDK_INT >= 33) activity.runOnUiThread { activity.setRecentsScreenshotEnabled(false) }
    }
}
