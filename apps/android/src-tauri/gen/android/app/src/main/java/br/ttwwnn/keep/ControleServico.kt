package br.ttwwnn.keep

import android.Manifest
import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.app.AlarmManager
import android.app.KeyguardManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Path
import android.graphics.Point
import android.graphics.Rect
import android.hardware.display.DisplayManager
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.wifi.WifiInfo
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.util.Base64
import android.view.Display
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityWindowInfo
import androidx.annotation.RequiresApi
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import java.text.Normalizer
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import javax.crypto.Mac
import javax.crypto.SecretKey

/** What the app's screen shows of the control: whether Android has the service on, whether the channel is open and,
 *  if not, why; where it listens, and on what network. */
data class EstadoDoControle(
    val ligado: Boolean,
    val aberto: Boolean,
    val motivo: String?,
    val endereco: String?,
    val rede: String?,
)

/**
 * The control of this phone by the paired computer the person chose (docs/android.md, "Controle pelo computador"): an
 * accessibility service, which only the person turns on, in Android's settings. On, it listens at the phone's
 * Tailscale address and nowhere else, and only on mobile data or on Wi-Fi networks the person marked private in the
 * app (Controle.kt); on any other network the channel closes. Each request comes proved with the key this phone made
 * and gave that computer, kept here in the Keystore (`keep-controle`), and does one thing a person would do: read the
 * screen, capture it, touch, swipe, type in the field with the focus, press back, home, recents or Enter, open an app.
 * With the phone locked it only reads: its PIN is never entered from the computer. It also turns Android's debugging
 * back on (`depuracao`), if the person gave the app that permission through adb. While the computer reads the screen
 * or acts, and for a minute after, a silent notification says so, with "Desligar", which turns the service off as the
 * app's switch does; an open channel nobody uses shows none (the app's screen says it is open). Where that notification
 * cannot show (the app's notifications off), the channel does not open. Nothing is logged: no request, no screen, no
 * text.
 */
@RequiresApi(30)
class ControleServico : AccessibilityService() {
    private val fio = HandlerThread("controle").apply { start() }
    private val manejo = Handler(fio.looper)

    /** The networks the phone is on, as the last callbacks said them (on `manejo`). */
    private class Rede(var capacidades: NetworkCapabilities? = null, var propriedades: LinkProperties? = null)
    private val redes = HashMap<Network, Rede>()
    private var observando: ConnectivityManager.NetworkCallback? = null
    private var servidor: Servidor? = null
    private val aleatorio = SecureRandom()

    /** Whether the notification of the use going on was posted: once, however many its requests (on `manejo`). */
    @Volatile
    var avisando = false
        private set

    /** The use over: a minute went by since its last request. One object, so that Android replaces its alarm. */
    private val acabouOUso = AlarmManager.OnAlarmListener { tiraAviso() }

    override fun onServiceConnected() {
        atual = this
        Depuracao.vigia(this)
        Depuracao.liga(this)
        Atualizacao.reabre(this)
        manejo.post {
            // One left in the drawer by a process that ended while in use: its alarm went with it.
            tiraAviso()
            observa()
            reavalia()
        }
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {}

    override fun onInterrupt() {}

    override fun onDestroy() {
        if (atual === this) atual = null
        runCatching { unregisterReceiver(Depuracao) }
        Depuracao.desliga(this)
        manejo.post {
            observando?.let { runCatching { conectividade().unregisterNetworkCallback(it) } }
            observando = null
            fecha("o controle está desligado")
            estado = DESLIGADO
            fio.quitSafely()
        }
        super.onDestroy()
    }

    private fun conectividade() = getSystemService(ConnectivityManager::class.java)

    // ------------------------------------------------------------------------------------------------ the network

    /** Each network the phone is on, Wi-Fi with its name (Android tells it only to an app with the location's
     *  permission), and the VPN with Tailscale's address: any change of them weighs again whether the channel opens. */
    private inner class Observa : ConnectivityManager.NetworkCallback {
        constructor() : super()

        @RequiresApi(31)
        constructor(flags: Int) : super(flags)

        override fun onCapabilitiesChanged(rede: Network, capacidades: NetworkCapabilities) {
            redes.getOrPut(rede) { Rede() }.capacidades = capacidades
            reavalia()
        }

        override fun onLinkPropertiesChanged(rede: Network, propriedades: LinkProperties) {
            redes.getOrPut(rede) { Rede() }.propriedades = propriedades
            reavalia()
        }

        override fun onLost(rede: Network) {
            redes.remove(rede)
            reavalia()
        }
    }

    private fun observa() {
        observando?.let { runCatching { conectividade().unregisterNetworkCallback(it) } }
        // What is known of the networks still there stays until they are told again: weighed in between, the channel
        // does not close and open again for nothing.
        @Suppress("DEPRECATION")
        redes.keys.retainAll(conectividade().allNetworks.toSet())
        // Every network, the VPN's included (a request leaves those out by itself). Registered again, it tells each
        // one again, with what Android lets this app see now (the Wi-Fi's name once the location is allowed).
        val pedido = NetworkRequest.Builder().removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN).build()
        val cb = if (Build.VERSION.SDK_INT >= 31) Observa(ConnectivityManager.NetworkCallback.FLAG_INCLUDE_LOCATION_INFO) else Observa()
        conectividade().registerNetworkCallback(pedido, cb, manejo)
        observando = cb
    }

    private fun wifisLigados(): List<Network> {
        val cm = conectividade()
        @Suppress("DEPRECATION")
        return cm.allNetworks.filter {
            cm.getNetworkCapabilities(it)?.let { c ->
                c.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) && !c.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
            } == true
        }
    }

    /** Whether the channel may be open now, and so it is; or why not, and so it is closed. On `manejo`. */
    private fun reavalia() {
        if (atual !== this) return
        // Which Wi-Fi networks the phone is on, asked of Android now, not taken from the callbacks: they come one
        // network at a time, and one not told yet would leave the channel open on it. Their names from the callbacks
        // (with the location), and a Wi-Fi without one closes.
        val wifis = wifisLigados()
            .map { n -> Controle.nomeDoWifi((redes[n]?.capacidades?.transportInfo as? WifiInfo)?.ssid) ?: wifiAtual(this) }
        val endereco = redes.values
            .filter { it.capacidades?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true }
            .flatMap { it.propriedades?.linkAddresses.orEmpty() }
            .map { it.address }
            .firstOrNull { Controle.daTailscale(it) }
            // A debug build without Tailscale (the emulator): this phone's loopback, which only adb's forwarding reaches.
            ?: if (BuildConfig.DEBUG) InetAddress.getByName("127.0.0.1") else null
        val motivo = when {
            chaveDoControle() == null -> "falta ligar o controle no app do Keep, que manda a chave ao computador"
            !avisosDoControle(this) -> "as notificações do Keep estão desligadas: sem o aviso, o controle não abre"
            else -> Controle.fechadoPelaRede(wifis, privadosDoControle(this))
                ?: if (endereco == null) "a Tailscale deste celular está desligada" else null
        }
        if (motivo == null && endereco != null) abre(endereco, wifis) else fecha(motivo ?: "sem endereço")
    }

    private fun abre(endereco: InetAddress, wifis: List<String?>) {
        val rede = if (wifis.isEmpty()) "dados móveis" else "Wi-Fi “${wifis.joinToString("”, “")}” (privado)"
        if (servidor?.endereco != endereco) {
            servidor?.fecha()
            servidor = null
            try {
                servidor = Servidor(endereco).also { it.start() }
            } catch (e: IOException) {
                estado = EstadoDoControle(true, false, "a porta ${Controle.PORTA} não abriu (${e.javaClass.simpleName})", null, rede)
                tiraAviso()
                return
            }
        }
        estado = EstadoDoControle(true, true, null, endereco.hostAddress, rede)
    }

    private fun fecha(motivo: String) {
        servidor?.fecha()
        servidor = null
        estado = EstadoDoControle(atual === this, false, motivo, null, null)
        tiraAviso()
    }

    // ------------------------------------------------------------------------------------------------ the channel

    /** The channel: one connection at a time, each one request (crates/keep/src/celular.rs). */
    private inner class Servidor(val endereco: InetAddress) : Thread("controle-canal") {
        private val ouvinte = ServerSocket().apply {
            reuseAddress = true
            bind(InetSocketAddress(endereco, Controle.PORTA), 4)
        }

        @Volatile
        private var atendendo: Socket? = null

        init {
            isDaemon = true
        }

        override fun run() {
            while (true) {
                val s = try {
                    ouvinte.accept()
                } catch (e: IOException) {
                    return
                }
                atendendo = s
                try {
                    atende(s)
                } catch (e: Exception) {
                    // The connection dropped or timed out: the next one.
                } finally {
                    runCatching { s.close() }
                    atendendo = null
                }
            }
        }

        fun fecha() {
            runCatching { ouvinte.close() }
            runCatching { atendendo?.close() }
        }
    }

    private fun atende(s: Socket) {
        val quem = s.inetAddress
        if (!Controle.daTailscale(quem) && !(BuildConfig.DEBUG && quem.isLoopbackAddress)) return
        s.soTimeout = 15_000
        s.tcpNoDelay = true
        val entrada = s.getInputStream().buffered()
        val saida = s.getOutputStream().buffered()
        val desafio = Base64.encodeToString(ByteArray(32).also { aleatorio.nextBytes(it) }, Base64.NO_WRAP)
        escreve(saida, JSONObject().put("keep", "controle").put("versao", 1).put("desafio", desafio))
        val v = leLinha(entrada, 64 shl 10)?.let { runCatching { JSONObject(it) }.getOrNull() } ?: return
        val pedido = v.optString("pedido")
        val prova = runCatching { Base64.decode(v.optString("prova"), Base64.NO_WRAP) }.getOrNull()
        val chave = chaveDoControle()
        if (chave == null || prova == null || !MessageDigest.isEqual(prova, provaDe(chave, desafio, pedido))) {
            escreve(saida, falha("a prova do pedido não confere: este celular tem outra chave (ligue o controle de novo no app)"))
            // One try a second, for whoever tries keys.
            Thread.sleep(1000)
            return
        }
        // The network may have changed since the connection came.
        val agora = estado
        if (!agora.aberto) return escreve(saida, falha("o controle fechou: ${agora.motivo}"))
        val p = runCatching { JSONObject(pedido) }.getOrNull() ?: return escreve(saida, falha("o pedido não se leu"))
        // Awake while it is done and answered: a screenshot over mobile data takes seconds.
        val acordado = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "keep:controle")
        acordado.acquire(90_000)
        try {
            escreve(saida, executa(p))
        } finally {
            if (acordado.isHeld) acordado.release()
        }
    }

    private fun provaDe(chave: SecretKey, desafio: String, pedido: String): ByteArray =
        Mac.getInstance("HmacSHA256").run {
            init(chave)
            doFinal(Controle.mensagem(desafio, pedido))
        }

    private fun escreve(saida: OutputStream, v: JSONObject) {
        saida.write(v.toString().toByteArray(Charsets.UTF_8))
        saida.write('\n'.code)
        saida.flush()
    }

    /** One line of at most `max` bytes; null at the end, or for a longer one. */
    private fun leLinha(entrada: InputStream, max: Int): String? {
        val linha = ByteArrayOutputStream()
        while (true) {
            val b = entrada.read()
            if (b < 0 || linha.size() > max) return null
            if (b == '\n'.code) return linha.toString("UTF-8")
            linha.write(b)
        }
    }

    private fun ok() = JSONObject().put("ok", true)

    private fun falha(erro: String) = JSONObject().put("ok", false).put("erro", erro)

    // ------------------------------------------------------------------------------------------------ the requests

    private fun executa(p: JSONObject): JSONObject = try {
        val acao = p.optString("acao")
        // What a locked phone answers too: what only reads, and the debugging, needed again after a restart.
        val so_le = acao == "tela" || acao == "captura" || acao == "estado" || acao == "depuracao" || acao == "trancar"
        when {
            !so_le && travado() -> falha("o celular está travado: o controle só lê até a pessoa destravar")
            !so_le && !ligada() -> falha("a tela está apagada: o controle só lê até a pessoa acendê-la")
            // Not the screen nor a touch: nothing to tell the person of.
            acao == "estado" -> ok().put("texto", estadoEmTexto())
            // The phone was stolen: with the notifications off too.
            acao == "trancar" -> {
                Depuracao.desliga(this)
                if (performGlobalAction(GLOBAL_ACTION_LOCK_SCREEN)) ok().put("texto", "Tela travada e depuração desligada") else falha("a tela não travou")
            }
            // Blocked since the channel opened (Android tells no one): nothing is read or done without the notification,
            // and the use ends there, so that the next one, once allowed, posts it again.
            !avisosDoControle(this) -> {
                manejo.post { tiraAviso() }
                falha("as notificações do controle estão desligadas no celular: sem o aviso, ele não lê nem toca")
            }
            else -> {
                manejo.post { emUso() }
                // Android keeps what it read of the windows until an event says they changed, and this service asks for
                // almost none: what changed inside one came back as it was before.
                if (Build.VERSION.SDK_INT >= 33) clearCache()
                when (acao) {
                    "tela" -> ok().put("texto", tela())
                    "captura" -> captura()
                    "toque" -> gesto(p.getInt("x"), p.getInt("y"), p.getInt("x"), p.getInt("y"), p.optLong("ms", 60))
                    "deslize" -> gesto(p.getInt("x1"), p.getInt("y1"), p.getInt("x2"), p.getInt("y2"), p.optLong("ms", 300))
                    "texto" -> texto(p.optString("texto"), p.optBoolean("trocar"))
                    "tecla" -> tecla(p.optString("tecla"))
                    "abre" -> abreApp(p.optString("app"))
                    "depuracao" -> depuracao()
                    else -> falha("“$acao” não é um pedido que este Keep conhece: atualize o app do celular")
                }
            }
        }
    } catch (e: Exception) {
        falha("não deu certo (${e.javaClass.simpleName})")
    }

    private val desligaSemFio = Runnable { Depuracao.semFio(this, false) }

    /** Awake until the wireless debugging is off again: asleep, the wait would stretch. A field: Android releases a
     *  lock nobody refers to. */
    private val acordadoPelaDepuracao by lazy {
        getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "keep:depuracao")
            .apply { setReferenceCounted(false) }
    }

    /** Android's USB debugging on, and the wireless one for as long as the computer takes to connect. With the app
     *  closed or a computer at the other end of the cable, neither. */
    private fun depuracao(): JSONObject {
        if (!Depuracao.pode(this)) return falha("o Keep do celular não tem a permissão de ligar a depuração")
        if (!Tailscale.aberto(this, naDuvida = false)) return falha("o Keep está fechado no celular: a depuração só liga com ele aberto")
        if (Depuracao.cabo) return falha("o celular está ligado por cabo a um computador: a depuração fica desligada")
        if (wifisLigados().isEmpty()) return falha("o celular está fora do Wi-Fi: a depuração sem fio não liga")
        acordadoPelaDepuracao.acquire(SEM_FIO_MS + 10_000)
        manejo.removeCallbacks(desligaSemFio)
        manejo.postDelayed(desligaSemFio, SEM_FIO_MS)
        Depuracao.liga(this)
        Depuracao.semFio(this, true)
        return ok().put("texto", "Depuração USB ligada; a sem fio, por 2 minutos")
    }

    private fun travado() = getSystemService(KeyguardManager::class.java).isDeviceLocked

    private fun ligada() = getSystemService(PowerManager::class.java).isInteractive

    @Suppress("DEPRECATION")
    private fun tamanho(): Point = Point().also {
        getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY).getRealSize(it)
    }

    /** The screen as text: each window, and in it each thing with a name or that a touch does something on, where
     *  to touch it (the middle of it), and what it is (a field, a switch on or off, the focus). */
    private fun tela(): String {
        val t = tamanho()
        val b = StringBuilder("Tela ${t.x}×${t.y}")
        if (!ligada()) b.append(" · apagada")
        if (travado()) b.append(" · travada (o controle só lê)")
        b.append('\n')
        val itens = mutableListOf<String>()
        for (j in windows) {
            if (itens.size >= LIMITE) break
            when (j.type) {
                AccessibilityWindowInfo.TYPE_INPUT_METHOD -> {
                    itens.add("== teclado aberto")
                    continue
                }
                AccessibilityWindowInfo.TYPE_ACCESSIBILITY_OVERLAY, AccessibilityWindowInfo.TYPE_MAGNIFICATION_OVERLAY -> continue
            }
            val raiz = j.root ?: continue
            val tipo = if (j.type == AccessibilityWindowInfo.TYPE_APPLICATION) "app" else "sistema"
            val titulo = j.title?.let { " “${limpo(it, 60)}”" } ?: ""
            itens.add("== $tipo ${raiz.packageName ?: "?"}$titulo${if (j.isActive) " (ativa)" else ""}")
            percorre(raiz, itens, 0)
        }
        itens.take(LIMITE).forEach { b.append(it).append('\n') }
        if (itens.size > LIMITE) b.append("… (a tela tem mais; role e leia de novo)\n")
        return b.toString()
    }

    /** `no` and what is under it into `itens`: whether anything went in. A thing without a name that a touch does
     *  something on goes in only when nothing under it has one (a button whose name is its text, below it). */
    private fun percorre(no: AccessibilityNodeInfo, itens: MutableList<String>, fundo: Int): Boolean {
        if (!no.isVisibleToUser || fundo > 60 || itens.size > LIMITE) return false
        val rotulo = (no.text ?: no.contentDescription)?.let { limpo(it, 200) }?.takeIf { it.isNotBlank() }
        if (rotulo != null) itens.add(linha(no, rotulo))
        var abaixo = false
        for (i in 0 until no.childCount) {
            val filho = no.getChild(i) ?: continue
            if (percorre(filho, itens, fundo + 1)) abaixo = true
        }
        val age = no.isClickable || no.isLongClickable || no.isEditable || no.isCheckable || no.isScrollable
        if (rotulo == null && age && !abaixo) {
            itens.add(linha(no, null))
            return true
        }
        return rotulo != null || abaixo
    }

    private fun linha(no: AccessibilityNodeInfo, rotulo: String?): String {
        val r = Rect().also { no.getBoundsInScreen(it) }
        val partes = mutableListOf<String>()
        tipo(no)?.let { partes.add("[$it]") }
        partes.add(if (rotulo != null) "“$rotulo”" else "(sem nome)")
        if (no.isEditable && no.isShowingHintText) partes.add("(vazio, essa é a dica)")
        if (no.isCheckable) partes.add(if (no.isChecked) "ligado" else "desligado")
        if (no.isFocused) partes.add("foco")
        if (no.isSelected) partes.add("selecionado")
        if (!no.isEnabled) partes.add("desativado")
        if (no.isScrollable) partes.add("rola")
        partes.add("@${r.centerX()},${r.centerY()}")
        return "- " + partes.joinToString(" ")
    }

    private fun tipo(no: AccessibilityNodeInfo): String? {
        val c = no.className?.toString()?.substringAfterLast('.') ?: ""
        return when {
            no.isEditable || c.contains("EditText") -> "campo"
            c.contains("Switch") || c.contains("Toggle") -> "chave"
            c.contains("CheckBox") -> "caixa"
            c.contains("RadioButton") -> "opção"
            c.contains("Button") -> "botão"
            c.contains("SeekBar") || c.contains("Slider") -> "barra"
            c.contains("Image") -> "imagem"
            no.isClickable -> "tocável"
            else -> null
        }
    }

    /** Text in one line of at most `max` letters. */
    private fun limpo(texto: CharSequence, max: Int): String {
        val uma = texto.toString().replace(Regex("\\s+"), " ").trim()
        return if (uma.length <= max) uma else uma.take(max) + "…"
    }

    private fun estadoEmTexto(): String = buildString {
        val e = estado
        append(if (e.aberto) "Controle aberto pela Tailscale em ${e.endereco}:${Controle.PORTA}" else "Controle fechado: ${e.motivo}")
        append('\n')
        e.rede?.let { append("Rede: ").append(it).append('\n') }
        append("Tela: ").append(if (ligada()) "ligada" else "apagada")
        append(if (travado()) ", travada (o controle só lê)" else ", destravada").append('\n')
        rootInActiveWindow?.packageName?.let { append("Na frente: ").append(it).append('\n') }
    }

    /** The screen in a PNG, as it shows (a window that refuses captures, black). */
    private fun captura(): JSONObject {
        var resultado: JSONObject? = null
        val fim = CountDownLatch(1)
        fun tenta(deNovo: Boolean) {
            takeScreenshot(Display.DEFAULT_DISPLAY, { manejo.post(it) }, object : TakeScreenshotCallback {
                override fun onSuccess(s: ScreenshotResult) {
                    resultado = try {
                        png(s)
                    } catch (e: Exception) {
                        falha("a captura não virou imagem (${e.javaClass.simpleName})")
                    }
                    fim.countDown()
                }

                override fun onFailure(codigo: Int) {
                    // Android allows one a third of a second or so.
                    if (codigo == ERROR_TAKE_SCREENSHOT_INTERVAL_TIME_SHORT && !deNovo) {
                        manejo.postDelayed({ tenta(true) }, 1100)
                        return
                    }
                    resultado = falha(
                        when (codigo) {
                            ERROR_TAKE_SCREENSHOT_SECURE_WINDOW -> "a tela tem uma janela protegida contra capturas"
                            ERROR_TAKE_SCREENSHOT_NO_ACCESSIBILITY_ACCESS -> "o Android não deu a captura a este serviço"
                            else -> "a captura falhou (código $codigo)"
                        }
                    )
                    fim.countDown()
                }
            })
        }
        tenta(false)
        if (!fim.await(30, TimeUnit.SECONDS)) return falha("a captura não veio")
        return resultado ?: falha("a captura não veio")
    }

    private fun png(s: ScreenshotResult): JSONObject {
        val buffer = s.hardwareBuffer
        try {
            val bitmap = Bitmap.wrapHardwareBuffer(buffer, s.colorSpace) ?: return falha("a captura veio vazia")
            val copia = bitmap.copy(Bitmap.Config.ARGB_8888, false)
            bitmap.recycle()
            val saida = ByteArrayOutputStream()
            copia.compress(Bitmap.CompressFormat.PNG, 100, saida)
            copia.recycle()
            return ok().put("png", Base64.encodeToString(saida.toByteArray(), Base64.NO_WRAP))
        } finally {
            buffer.close()
        }
    }

    /** A touch where it starts and ends at one point, held `ms`; a swipe otherwise. */
    private fun gesto(x1: Int, y1: Int, x2: Int, y2: Int, ms: Long): JSONObject {
        val t = tamanho()
        if (listOf(x1, x2).any { it !in 0 until t.x } || listOf(y1, y2).any { it !in 0 until t.y }) {
            return falha("fora da tela, que tem ${t.x}×${t.y}")
        }
        val maximo = GestureDescription.getMaxGestureDuration()
        if (ms !in 1..maximo) return falha("o tempo vai de 1 a $maximo ms")
        val caminho = Path().apply {
            moveTo(x1.toFloat(), y1.toFloat())
            if (x1 != x2 || y1 != y2) lineTo(x2.toFloat(), y2.toFloat())
        }
        val gesto = GestureDescription.Builder().addStroke(GestureDescription.StrokeDescription(caminho, 0, ms)).build()
        val fim = CountDownLatch(1)
        var feito = false
        val aceito = dispatchGesture(gesto, object : GestureResultCallback() {
            override fun onCompleted(g: GestureDescription?) {
                feito = true
                fim.countDown()
            }

            override fun onCancelled(g: GestureDescription?) {
                fim.countDown()
            }
        }, manejo)
        if (!aceito) return falha("o Android não aceitou o gesto")
        if (!fim.await(ms + 5000, TimeUnit.MILLISECONDS) || !feito) return falha("o gesto foi interrompido")
        return ok().put("texto", if (x1 == x2 && y1 == y2) "tocou em $x1,$y1" else "deslizou de $x1,$y1 a $x2,$y2")
    }

    /** `texto` in the field with the focus, after what it has (or in its place). */
    private fun texto(texto: String, trocar: Boolean): JSONObject {
        val campo = findFocus(AccessibilityNodeInfo.FOCUS_INPUT)?.takeIf { it.isEditable }
            ?: return falha("nenhum campo de texto tem o foco: toque nele antes")
        val antes = if (campo.isShowingHintText) "" else campo.text?.toString().orEmpty()
        val novo = if (trocar) texto else antes + texto
        val args = Bundle().apply { putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, novo) }
        if (!campo.performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, args)) return falha("o campo não aceitou o texto")
        return ok().put("texto", if (trocar) "o campo ficou com o texto" else "digitou ${texto.length} letras")
    }

    private fun tecla(tecla: String): JSONObject {
        val global = when (tecla) {
            "voltar" -> GLOBAL_ACTION_BACK
            "inicio" -> GLOBAL_ACTION_HOME
            "recentes" -> GLOBAL_ACTION_RECENTS
            "notificacoes" -> GLOBAL_ACTION_NOTIFICATIONS
            "ajustes" -> GLOBAL_ACTION_QUICK_SETTINGS
            "enter" -> null
            else -> return falha("a tecla “$tecla” não existe aqui")
        }
        if (global != null) {
            return if (performGlobalAction(global)) ok().put("texto", "apertou $tecla") else falha("o Android não fez “$tecla”")
        }
        val campo = findFocus(AccessibilityNodeInfo.FOCUS_INPUT) ?: return falha("nenhum campo tem o foco para o Enter")
        return if (campo.performAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_IME_ENTER.id)) {
            ok().put("texto", "apertou enter")
        } else {
            falha("o campo não aceitou o Enter")
        }
    }

    /** The app the launcher shows by that name (or that package), opened as its icon opens it. */
    private fun abreApp(nome: String): JSONObject {
        val pm = packageManager
        val apps = pm.queryIntentActivities(Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), 0)
            .map { it.activityInfo.packageName to it.loadLabel(pm).toString() }
            .distinctBy { it.first }
        val procurado = normaliza(nome)
        val achados = apps.filter { it.first == nome }
            .ifEmpty { apps.filter { normaliza(it.second) == procurado } }
            .ifEmpty { apps.filter { normaliza(it.second).contains(procurado) } }
        val (pacote, rotulo) = achados.singleOrNull() ?: return falha(
            if (achados.isEmpty()) "nenhum app se chama “$nome”"
            else "mais de um app: ${achados.take(8).joinToString { "${it.second} (${it.first})" }}"
        )
        val intent = pm.getLaunchIntentForPackage(pacote)?.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            ?: return falha("$rotulo não abre pelo lançador")
        startActivity(intent)
        return ok().put("texto", "abriu $rotulo ($pacote)")
    }

    private fun normaliza(s: String) =
        Normalizer.normalize(s, Normalizer.Form.NFD).replace(Regex("\\p{M}"), "").lowercase(Locale.ROOT).trim()

    // ------------------------------------------------------------------------------------------------ the notice

    /** The computer reads the screen or acts: the notification that says so, posted at the first request of a use and
     *  not again by the next ones, each of which puts its end a minute ahead. On `manejo`. */
    private fun emUso() {
        // Closed since the request came: its notification went with it.
        if (!estado.aberto) return
        if (!avisando) {
            avisando = true
            avisa()
        }
        // An alarm, not the handler's clock, which stops while the phone sleeps.
        getSystemService(AlarmManager::class.java).setExact(
            AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + USO_MS, "keep:controle", acabouOUso, manejo,
        )
    }

    private fun tiraAviso() {
        getSystemService(AlarmManager::class.java).cancel(acabouOUso)
        avisando = false
        NotificationManagerCompat.from(this).cancel(AVISO, 0)
    }

    private fun avisa() {
        val computador = getSharedPreferences(PREFERENCIAS, MODE_PRIVATE).getString("computador", null) ?: "O computador pareado"
        val desliga = PendingIntent.getBroadcast(
            this, 0, Intent(this, ControleReceptor::class.java).setAction(DESLIGA), PendingIntent.FLAG_IMMUTABLE,
        )
        val abre = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val aviso = NotificationCompat.Builder(this, CANAL)
            .setSmallIcon(R.drawable.ic_aviso)
            .setContentTitle("Em uso pelo computador")
            .setContentText("$computador lê a tela ou toca nela.")
            .setOngoing(true)
            .setContentIntent(abre)
            .addAction(0, "Desligar", desliga)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
        NotificationManagerCompat.from(this).notify(AVISO, 0, aviso)
    }

    companion object {
        const val DESLIGA = "br.ttwwnn.keep.CONTROLE_DESLIGA"
        private const val AVISO = "controle"

        /** How long the notification stays after the last request of a use. */
        private const val USO_MS = 60_000L
        private const val LIMITE = 600

        /** How long the wireless debugging stays on for the computer to connect. */
        private const val SEM_FIO_MS = 120_000L

        private val DESLIGADO = EstadoDoControle(false, false, "o controle está desligado", null, null)

        /** The service Android has on, while it is. */
        @Volatile
        var atual: ControleServico? = null
            private set

        @Volatile
        var estado: EstadoDoControle = DESLIGADO
            private set

        /** Off, as the person asks in the app or in the notification: the channel closes, and Android takes the
         *  service off until the person turns it on again in its settings. */
        fun desliga(): Boolean {
            val s = atual ?: return false
            s.manejo.post {
                s.fecha("o controle está desligado")
                s.disableSelf()
            }
            return true
        }

        /** The person's list, the key or a permission changed in the app: the networks asked again, and weighed. */
        fun reavaliaJa() {
            atual?.let { s ->
                s.manejo.post {
                    s.observa()
                    s.reavalia()
                }
            }
        }
    }
}

/** "Desligar" of the notification: this app's own, never another's (not exported). */
class ControleReceptor : BroadcastReceiver() {
    override fun onReceive(contexto: Context, intent: Intent) {
        if (intent.action == ControleServico.DESLIGA && Build.VERSION.SDK_INT >= 30) ControleServico.desliga()
    }
}

/** The preferences of the control: the person's private Wi-Fi networks, and the computer the key was given to. */
internal const val PREFERENCIAS = "controle"

/** The key in the Keystore: HMAC-SHA256, put there by the app and never out of it again. */
internal const val APELIDO_DO_CONTROLE = "keep-controle"

private const val CANAL = "controle"

internal fun chaveDoControle(): SecretKey? = runCatching {
    KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.getKey(APELIDO_DO_CONTROLE, null) as? SecretKey
}.getOrNull()

internal fun privadosDoControle(contexto: Context): Set<String> =
    contexto.getSharedPreferences(PREFERENCIAS, Context.MODE_PRIVATE).getStringSet("privados", null).orEmpty()

internal fun canalDoControle(contexto: Context) {
    if (Build.VERSION.SDK_INT < 26) return
    contexto.getSystemService(NotificationManager::class.java).createNotificationChannel(
        NotificationChannel(CANAL, "Controle pelo computador", NotificationManager.IMPORTANCE_LOW).apply {
            description = "O computador pareado está lendo a tela ou tocando neste celular. Sem som, e some 1 min depois."
        }
    )
}

/** Whether the control's notification can show: without it, the channel stays closed. */
internal fun avisosDoControle(contexto: Context): Boolean {
    val nm = NotificationManagerCompat.from(contexto)
    if (!nm.areNotificationsEnabled()) return false
    if (Build.VERSION.SDK_INT >= 33 &&
        ContextCompat.checkSelfPermission(contexto, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
    ) return false
    if (Build.VERSION.SDK_INT >= 26) {
        canalDoControle(contexto)
        if (nm.getNotificationChannel(CANAL)?.importance == NotificationManager.IMPORTANCE_NONE) return false
    }
    return true
}

/** The name of the Wi-Fi the phone is on, when Android tells it (the location's permission, the location on). */
@Suppress("DEPRECATION")
internal fun wifiAtual(contexto: Context): String? =
    Controle.nomeDoWifi(contexto.applicationContext.getSystemService(WifiManager::class.java)?.connectionInfo?.ssid)

/**
 * The names of the Wi-Fi networks the phone is on now (null for one Android did not name), handed to `entrega` once, on
 * the main thread: asked of Android with the location, as Android 12 and later name a Wi-Fi only so. Empty off Wi-Fi.
 */
internal fun wifisAgora(contexto: Context, entrega: (List<String?>) -> Unit) {
    val cm = contexto.getSystemService(ConnectivityManager::class.java)
    @Suppress("DEPRECATION")
    val quantos = cm.allNetworks.count {
        cm.getNetworkCapabilities(it)?.let { c ->
            c.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) && !c.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
        } == true
    }
    val principal = Handler(Looper.getMainLooper())
    if (quantos == 0 || Build.VERSION.SDK_INT < 31) {
        val wifis = if (quantos == 0) emptyList() else listOf(wifiAtual(contexto))
        principal.post { entrega(wifis) }
        return
    }
    val vistos = LinkedHashMap<Network, String?>()
    var feito = false
    lateinit var cb: ConnectivityManager.NetworkCallback
    fun fim() {
        if (feito) return
        feito = true
        runCatching { cm.unregisterNetworkCallback(cb) }
        entrega(vistos.values.toList().ifEmpty { listOf(null) })
    }
    cb = object : ConnectivityManager.NetworkCallback(ConnectivityManager.NetworkCallback.FLAG_INCLUDE_LOCATION_INFO) {
        override fun onCapabilitiesChanged(rede: Network, capacidades: NetworkCapabilities) {
            vistos[rede] = Controle.nomeDoWifi((capacidades.transportInfo as? WifiInfo)?.ssid)
            if (vistos.size >= quantos) fim()
        }
    }
    cm.registerNetworkCallback(NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build(), cb, principal)
    principal.postDelayed({ fim() }, 1000)
}

/** This phone's address in the tailnet, while Tailscale is on. */
@Suppress("DEPRECATION")
internal fun enderecoDaTailscale(contexto: Context): InetAddress? {
    val cm = contexto.getSystemService(ConnectivityManager::class.java)
    return cm.allNetworks
        .filter { cm.getNetworkCapabilities(it)?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true }
        .flatMap { cm.getLinkProperties(it)?.linkAddresses.orEmpty() }
        .map { it.address }
        .firstOrNull { Controle.daTailscale(it) }
}
