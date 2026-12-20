package br.ttwwnn.keep

import android.Manifest
import android.annotation.SuppressLint
import android.app.KeyguardManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothHeadset
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.ToneGenerator
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.util.TypedValue
import android.view.Gravity
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.google.android.material.button.MaterialButton
import java.util.Locale

/*
 * The phone's assistant (docs/android.md, "Assistente do celular"). The app is one of Android's digital assistants (the
 * role android.app.role.ASSISTANT, for which an exported activity of ACTION_ASSIST qualifies), and takes the voice
 * button of a Bluetooth headset (ACTION_VOICE_COMMAND: HFP's AT+BVRA) and the long press on its media button with the
 * screen locked (ACTION_VOICE_SEARCH_HANDS_FREE); never ACTION_WEB_SEARCH. The person speaks, sees what was understood,
 * and it goes to the first paired computer with a command for it (`keep ia assistente` there); each answer the command
 * writes is spoken in the headset as soon as it comes, unless it says not to (a link, a list). Over the lock screen,
 * and in a process of its own (`:assistente`), without the page: the app's process, its page and its tabs are left as
 * they are, and ending one does not end the other.
 */

/** The core's side (src-tauri/src/assistente.rs): the request to the computers, and the device's key it signs with,
 *  asked from any of its threads. */
internal object AssistenteNativo {
    /** The app's, for the key the first time it is made (Chaves.publica); set before every request. */
    @Volatile
    lateinit var contexto: Context

    init {
        System.loadLibrary("keep_android_lib")
    }

    interface Ouvinte {
        fun resposta(texto: String, voz: Boolean)
        fun falha(fala: String?, detalhe: String)
    }

    /** Blocks until the command there ends, or the request fails (5 minutes and a half at most): on a thread of its own.
     *  `pasta` is the app's own (computadores.json); answers and failure go to `ouvinte`, on that thread. */
    @JvmStatic
    external fun pede(pasta: String, pedido: String, ouvinte: Ouvinte)

    @JvmStatic
    fun ponto(@Suppress("UNUSED_PARAMETER") dados: ByteArray): ByteArray = Chaves.ponto(contexto)

    @JvmStatic
    fun assina(dados: ByteArray): ByteArray = Chaves.assina(contexto, dados)

    @JvmStatic
    fun abre(dados: ByteArray): ByteArray = Chaves.abre(dados)

    @JvmStatic
    fun tailscaleSobe(): Long = Tailscale.sobe()
}

/** The voice of the answers (TextToSpeech in Brazilian Portuguese), as an assistant's sound: the music lowers while it
 *  speaks. On the main thread. */
internal object Voz {
    private var tts: TextToSpeech? = null
    private var pronta = false
    private val antes = mutableListOf<String>()
    private var naFila = 0
    private var foco: AudioFocusRequest? = null
    private var audio: AudioManager? = null
    private val principal = Handler(Looper.getMainLooper())

    /** Told when nothing is left to say. */
    var calou: (() -> Unit)? = null

    val falando: Boolean get() = naFila > 0 || antes.isNotEmpty()

    private val atributos: AudioAttributes = AudioAttributes.Builder()
        .setUsage(if (Build.VERSION.SDK_INT >= 26) AudioAttributes.USAGE_ASSISTANT else AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        .build()

    fun fala(contexto: Context, texto: String) {
        val app = contexto.applicationContext
        if (tts == null) {
            tts = TextToSpeech(app) { status ->
                principal.post {
                    val t = tts
                    if (status == TextToSpeech.SUCCESS && t != null) {
                        prepara(t)
                        pronta = true
                        antes.forEach { diz(app, it) }
                    } else {
                        // No voice on the phone: shown only, and the next answer tries again.
                        t?.shutdown()
                        tts = null
                    }
                    antes.clear()
                    if (!falando) calou?.invoke()
                }
            }
        }
        if (pronta) diz(app, texto) else antes.add(texto)
    }

    private fun prepara(t: TextToSpeech) {
        t.setLanguage(Locale.forLanguageTag("pt-BR"))
        t.setAudioAttributes(atributos)
        t.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(id: String?) {}
            override fun onDone(id: String?) {
                principal.post { acabou(id) }
            }
            @Deprecated("Deprecated in Java")
            override fun onError(id: String?) {
                principal.post { acabou(id) }
            }
            override fun onStop(id: String?, interrompida: Boolean) {
                principal.post { acabou(id) }
            }
        })
    }

    private var numero = 0
    /** Changed by `cala`: the end of what was said before it, told late, is not the end of what is said after. */
    private var vez = 0

    private fun diz(contexto: Context, texto: String) {
        val t = tts ?: return
        if (naFila == 0) pedeFoco(contexto)
        naFila++
        val id = "$vez-${numero++}"
        if (t.speak(texto, TextToSpeech.QUEUE_ADD, null, id) != TextToSpeech.SUCCESS) acabou(id)
    }

    private fun acabou(id: String?) {
        if (id?.substringBefore('-') != vez.toString()) return
        naFila = (naFila - 1).coerceAtLeast(0)
        if (naFila == 0) {
            largaFoco()
            calou?.invoke()
        }
    }

    /** Quiet at once: what is being said and what waits to be. */
    fun cala() {
        vez++
        antes.clear()
        naFila = 0
        tts?.stop()
        largaFoco()
        calou?.invoke()
    }

    /** The engine let go: nothing of the assistant is open any more. */
    fun encerra() {
        cala()
        tts?.shutdown()
        tts = null
        pronta = false
    }

    private fun pedeFoco(contexto: Context) {
        if (Build.VERSION.SDK_INT < 26) return
        val pedido = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK).setAudioAttributes(atributos).build()
        val a = contexto.getSystemService(AudioManager::class.java)
        a.requestAudioFocus(pedido)
        foco = pedido
        audio = a
    }

    private fun largaFoco() {
        val f = foco ?: return
        foco = null
        if (Build.VERSION.SDK_INT >= 26) audio?.abandonAudioFocusRequest(f)
    }
}

/**
 * The request on its way and its answers, until the last is spoken: a foreground service, so it goes on with the screen
 * off or locked (the person put the phone away after asking), and the CPU awake while it waits (5 minutes and a half at
 * most). Tailscale, off with the app closed (Tailscale.kt), is turned on for it and off again after, unless the app was
 * opened meanwhile. Its notification says only that it waits or speaks, never what was asked or answered.
 */
class AssistenteServico : Service() {
    private val principal = Handler(Looper.getMainLooper())
    private var acordado: PowerManager.WakeLock? = null
    private var ligouTailscale = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        Voz.calou = { terminaSeAcabou() }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        poeNaFrente()
        val texto = intent?.getStringExtra(TEXTO)?.trim().orEmpty()
        if (texto.isEmpty()) {
            terminaSeAcabou()
            return START_NOT_STICKY
        }
        respostas.clear()
        falha = null
        if (pendentes++ == 0) segura()
        avisa()
        val pasta = dataDir.absolutePath
        val pedido = texto
        AssistenteNativo.contexto = applicationContext
        Thread {
            val ouvinte = object : AssistenteNativo.Ouvinte {
                override fun resposta(texto: String, voz: Boolean) {
                    principal.post { recebe(texto, voz) }
                }

                override fun falha(fala: String?, detalhe: String) {
                    principal.post { falhou(fala, detalhe) }
                }
            }
            try {
                AssistenteNativo.pede(pasta, pedido, ouvinte)
            } catch (e: Throwable) {
                principal.post { falhou("O assistente falhou neste celular.", e.toString()) }
            }
            principal.post {
                if (--pendentes == 0) solta()
                avisa()
                terminaSeAcabou()
            }
        }.start()
        return START_NOT_STICKY
    }

    private fun recebe(texto: String, voz: Boolean) {
        respostas.add(texto)
        if (voz) Voz.fala(this, texto)
        avisa()
    }

    private fun falhou(fala: String?, detalhe: String) {
        falha = detalhe
        if (fala != null) Voz.fala(this, fala)
        avisa()
    }

    private fun segura() {
        acordado = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "keep:assistente").apply {
            setReferenceCounted(false)
            acquire(6 * 60 * 1000L)
        }
        ligouTailscale = Tailscale.ligaParaOAssistente(this)
    }

    private fun solta() {
        acordado?.let { if (it.isHeld) it.release() }
        acordado = null
        if (ligouTailscale) Tailscale.desligaDoAssistente(this)
        ligouTailscale = false
    }

    private fun terminaSeAcabou() {
        if (pendentes > 0 || Voz.falando) return
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        solta()
        Voz.calou = null
        if (!AssistenteActivity.aberta) Voz.encerra()
        super.onDestroy()
    }

    private fun poeNaFrente() {
        if (Build.VERSION.SDK_INT >= 26) {
            getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CANAL, "Assistente", NotificationManager.IMPORTANCE_LOW).apply {
                    description = "Enquanto o assistente espera a resposta do computador e a fala."
                }
            )
        }
        val ver = PendingIntent.getActivity(
            this, 0,
            Intent(this, AssistenteActivity::class.java).putExtra(AssistenteActivity.VER, true),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val aviso = NotificationCompat.Builder(this, CANAL)
            .setSmallIcon(R.drawable.ic_aviso)
            .setContentTitle("Assistente do Keep")
            .setContentText(if (pendentes > 0) "Esperando a resposta do computador." else "Falando a resposta.")
            .setContentIntent(ver)
            .setOngoing(true)
            .setSilent(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
        val tipo = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0
        ServiceCompat.startForeground(this, ID, aviso, tipo)
    }

    /** The screen and the notification, as things are now. */
    private fun avisa() {
        poeNaFrente()
        observador?.invoke()
    }

    companion object {
        private const val ID = 7
        private const val CANAL = "assistente"
        private const val TEXTO = "texto"

        /** What the screen shows (main thread only): the answers to the last request, and why it failed. */
        internal val respostas = mutableListOf<String>()
        internal var falha: String? = null
        internal var pendentes = 0
        internal var observador: (() -> Unit)? = null

        /** `texto` to the computers, from the assistant's screen (an explicit intent to a service no other app reaches). */
        fun pede(contexto: Context, texto: String) {
            ContextCompat.startForegroundService(contexto, Intent(contexto, AssistenteServico::class.java).putExtra(TEXTO, texto))
        }
    }
}

/**
 * The Bluetooth headset's microphone for the listening, when one is connected: the voice recognition of HFP (the
 * answer the headset waits for after its button, which opens the audio to it), when Android lets this app speak to
 * the headset (BLUETOOTH_CONNECT); else the call audio routed to it. `liga` says when the microphone is there, or that
 * there is none, in 3 s at most; `solta` gives it back.
 */
private class Fone(private val contexto: Context) {
    private val audio = contexto.getSystemService(AudioManager::class.java)
    private val principal = Handler(Looper.getMainLooper())
    private val adaptador: BluetoothAdapter? = contexto.getSystemService(BluetoothManager::class.java)?.adapter
    private var headset: BluetoothHeadset? = null
    private var aparelho: BluetoothDevice? = null
    private var roteado = false
    private var receptor: BroadcastReceiver? = null
    private var soltou = false

    /** Whether the microphone the recognizer hears is the headset's. */
    var ligado = false
        private set

    private fun pode(permissao: String) =
        ContextCompat.checkSelfPermission(contexto, permissao) == PackageManager.PERMISSION_GRANTED

    @SuppressLint("MissingPermission")
    private fun temFone(): Boolean = if (Build.VERSION.SDK_INT >= 31) {
        audio.availableCommunicationDevices.any { it.type == AudioDeviceInfo.TYPE_BLUETOOTH_SCO || it.type == AudioDeviceInfo.TYPE_BLE_HEADSET }
    } else {
        audio.isBluetoothScoAvailableOffCall &&
            runCatching { adaptador?.getProfileConnectionState(BluetoothProfile.HEADSET) == BluetoothProfile.STATE_CONNECTED }.getOrDefault(false)
    }

    fun liga(pronto: () -> Unit) {
        var foi = false
        val segue = {
            if (!foi && !soltou) {
                foi = true
                principal.removeCallbacksAndMessages(null)
                pronto()
            }
        }
        if (!temFone()) return segue()
        ligado = true
        principal.postDelayed(segue, 3000)
        val r = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                if (i.getIntExtra(AudioManager.EXTRA_SCO_AUDIO_STATE, -1) == AudioManager.SCO_AUDIO_STATE_CONNECTED) segue()
            }
        }
        receptor = r
        ContextCompat.registerReceiver(
            contexto, r, IntentFilter(AudioManager.ACTION_SCO_AUDIO_STATE_UPDATED), ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        if (Build.VERSION.SDK_INT >= 31 && !pode(Manifest.permission.BLUETOOTH_CONNECT)) return rota(segue)
        reconhecimento(segue)
    }

    @SuppressLint("MissingPermission")
    private fun reconhecimento(segue: () -> Unit) {
        val a = adaptador ?: return rota(segue)
        val pediu = runCatching {
            a.getProfileProxy(contexto, object : BluetoothProfile.ServiceListener {
                override fun onServiceConnected(perfil: Int, proxy: BluetoothProfile) {
                    val h = proxy as BluetoothHeadset
                    headset = h
                    if (soltou) return solta()
                    val d = runCatching { h.connectedDevices.firstOrNull() }.getOrNull()
                    if (d != null && runCatching { h.startVoiceRecognition(d) }.getOrDefault(false)) aparelho = d else rota(segue)
                }

                override fun onServiceDisconnected(perfil: Int) {
                    headset = null
                }
            }, BluetoothProfile.HEADSET)
        }.getOrDefault(false)
        if (!pediu) rota(segue)
    }

    /** The call audio to the headset, as a call app does: the microphone the recognizer hears goes with it. */
    private fun rota(segue: () -> Unit) {
        if (Build.VERSION.SDK_INT >= 31) {
            val d = audio.availableCommunicationDevices.firstOrNull {
                it.type == AudioDeviceInfo.TYPE_BLUETOOTH_SCO || it.type == AudioDeviceInfo.TYPE_BLE_HEADSET
            }
            roteado = d != null && audio.setCommunicationDevice(d)
            // LE Audio has no SCO to say it is up.
            if (roteado && d?.type == AudioDeviceInfo.TYPE_BLE_HEADSET) principal.postDelayed(segue, 500)
        } else {
            @Suppress("DEPRECATION")
            audio.startBluetoothSco()
            @Suppress("DEPRECATION")
            audio.isBluetoothScoOn = true
            roteado = true
        }
        if (!roteado) {
            ligado = false
            segue()
        }
    }

    @SuppressLint("MissingPermission")
    fun solta() {
        soltou = true
        principal.removeCallbacksAndMessages(null)
        receptor?.let { runCatching { contexto.unregisterReceiver(it) } }
        receptor = null
        val h = headset
        val d = aparelho
        if (h != null && d != null) runCatching { h.stopVoiceRecognition(d) }
        aparelho = null
        if (h != null) runCatching { adaptador?.closeProfileProxy(BluetoothProfile.HEADSET, h) }
        headset = null
        if (roteado) {
            if (Build.VERSION.SDK_INT >= 31) {
                audio.clearCommunicationDevice()
            } else {
                @Suppress("DEPRECATION")
                audio.isBluetoothScoOn = false
                @Suppress("DEPRECATION")
                audio.stopBluetoothSco()
            }
        }
        roteado = false
        ligado = false
    }
}

/**
 * What the assistant's button opens, over the lock screen too: it listens (in Brazilian Portuguese, through the
 * headset's microphone when one is connected), shows what it understood and sends it, and then shows the answers as
 * they come (only with the phone unlocked: on the lock screen they are only spoken). A press during the speech quiets
 * it and listens again; the request before goes on, and its answers still come. Without speech recognition on the
 * phone, or after one that understood nothing, the request may be written. Nothing given to it by another app is sent:
 * only what the person said or wrote here.
 */
class AssistenteActivity : AppCompatActivity() {
    private val principal = Handler(Looper.getMainLooper())
    private var reconhecedor: SpeechRecognizer? = null
    private var fone: Fone? = null
    private var pedindoPermissao = false
    private lateinit var estado: TextView
    private lateinit var ouvido: TextView
    private lateinit var lista: TextView
    private lateinit var campo: EditText

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        aberta = true
        if (Build.VERSION.SDK_INT >= 27) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        } else {
            @Suppress("DEPRECATION")
            window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
        }
        monta()
        AssistenteServico.observador = { mostra() }
        comeca(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        comeca(intent)
    }

    private fun comeca(intent: Intent) {
        mostra()
        // The notification's tap: only to see.
        if (intent.action == null && intent.getBooleanExtra(VER, false)) return
        ouve()
    }

    private fun dp(n: Int) = TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, n.toFloat(), resources.displayMetrics).toInt()

    private fun texto(sp: Float, negrito: Boolean = false) = TextView(this).apply {
        setTextSize(TypedValue.COMPLEX_UNIT_SP, sp)
        if (negrito) setTypeface(typeface, android.graphics.Typeface.BOLD)
        setPadding(0, dp(6), 0, dp(6))
    }

    private fun monta() {
        val coluna = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(24), dp(24), dp(24), dp(24))
        }
        coluna.addView(texto(22f, true).apply { text = "Assistente" })
        estado = texto(16f).also { coluna.addView(it) }
        ouvido = texto(22f).also { coluna.addView(it) }
        lista = texto(17f).also { coluna.addView(it) }
        val linha = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
        }
        campo = EditText(this).apply {
            hint = "Ou escreva o pedido"
            imeOptions = EditorInfo.IME_ACTION_SEND
            setSingleLine(false)
            maxLines = 4
            setOnEditorActionListener { _, acao, _ ->
                (acao == EditorInfo.IME_ACTION_SEND).also { if (it) enviaOEscrito() }
            }
        }
        linha.addView(campo, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        linha.addView(MaterialButton(this).apply {
            text = "Enviar"
            setOnClickListener { enviaOEscrito() }
        })
        coluna.addView(linha)
        coluna.addView(MaterialButton(this).apply {
            text = "Falar de novo"
            setOnClickListener { ouve() }
        })
        val rolagem = ScrollView(this).apply { addView(coluna) }
        setContentView(rolagem)
        ViewCompat.setOnApplyWindowInsetsListener(rolagem) { vista, insets ->
            val m = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
            )
            vista.setPadding(m.left, m.top, m.right, m.bottom)
            WindowInsetsCompat.CONSUMED
        }
    }

    private fun enviaOEscrito() {
        val t = campo.text.toString().trim()
        if (t.isEmpty()) return
        campo.setText("")
        paraDeOuvir()
        envia(t)
    }

    /** The answers, only with the phone unlocked; the failure, always. */
    private fun mostra() {
        val r = AssistenteServico.respostas
        val travado = getSystemService(KeyguardManager::class.java).isKeyguardLocked
        val partes = mutableListOf<String>()
        if (r.isNotEmpty()) {
            partes += if (travado) "${r.size} ${if (r.size == 1) "resposta" else "respostas"}: destrave o celular para ler."
            else r.joinToString("\n\n")
        }
        AssistenteServico.falha?.let { partes += it }
        if (AssistenteServico.pendentes > 0 && r.isEmpty()) partes += "Esperando a resposta do computador…"
        lista.text = partes.joinToString("\n\n")
    }

    override fun onResume() {
        super.onResume()
        mostra()
    }

    private fun pode(permissao: String) =
        ContextCompat.checkSelfPermission(this, permissao) == PackageManager.PERMISSION_GRANTED

    private fun ouve() {
        // A press during the speech quiets it: the person is about to speak.
        Voz.cala()
        paraDeOuvir()
        if (!pode(Manifest.permission.RECORD_AUDIO)) {
            val pedidas = mutableListOf(Manifest.permission.RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= 31) pedidas += Manifest.permission.BLUETOOTH_CONNECT
            pedindoPermissao = true
            estado.text = "O assistente precisa do microfone."
            ActivityCompat.requestPermissions(this, pedidas.toTypedArray(), PERMISSAO)
            return
        }
        if (!SpeechRecognizer.isRecognitionAvailable(this)) {
            estado.text = "Este celular não reconhece voz: escreva o pedido."
            Voz.fala(this, "Escreva o pedido na tela.")
            return
        }
        estado.text = "Um momento…"
        ouvido.text = ""
        val f = Fone(this)
        fone = f
        f.liga { escuta(f) }
    }

    override fun onRequestPermissionsResult(codigo: Int, permissoes: Array<out String>, resultados: IntArray) {
        super.onRequestPermissionsResult(codigo, permissoes, resultados)
        if (codigo != PERMISSAO) return
        pedindoPermissao = false
        if (pode(Manifest.permission.RECORD_AUDIO)) {
            ouve()
        } else {
            estado.text = "Sem o microfone, escreva o pedido (ou permita o microfone ao Keep nos ajustes do Android)."
        }
    }

    private fun escuta(f: Fone) {
        val r = SpeechRecognizer.createSpeechRecognizer(this)
        reconhecedor = r
        r.setRecognitionListener(object : RecognitionListener {
            override fun onReadyForSpeech(params: Bundle?) {
                estado.text = if (f.ligado) "Pode falar (pelo fone)." else "Pode falar."
                bipe(f.ligado)
            }

            override fun onBeginningOfSpeech() {}
            override fun onRmsChanged(rmsdB: Float) {}
            override fun onBufferReceived(buffer: ByteArray?) {}
            override fun onEndOfSpeech() {
                estado.text = "Entendendo…"
            }

            override fun onPartialResults(parciais: Bundle?) {
                parciais?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.let { ouvido.text = it }
            }

            override fun onResults(resultados: Bundle?) {
                val t = resultados?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.trim().orEmpty()
                paraDeOuvir()
                if (t.isEmpty()) naoEntendeu() else envia(t)
            }

            override fun onError(erro: Int) {
                if (reconhecedor !== r) return
                paraDeOuvir()
                when (erro) {
                    SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> naoEntendeu()
                    SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> estado.text = "Permita o microfone ao Keep nos ajustes do Android."
                    else -> {
                        estado.text = "O reconhecimento de voz falhou (erro $erro). Escreva o pedido ou fale de novo."
                        Voz.fala(this@AssistenteActivity, "O reconhecimento de voz falhou.")
                    }
                }
            }

            override fun onEvent(tipo: Int, params: Bundle?) {}
        })
        val pedido = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE, "pt-BR")
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            .putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
            .putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, packageName)
        r.startListening(pedido)
    }

    /** A short tone that says the listening began, in the headset when it hears. */
    private fun bipe(peloFone: Boolean) {
        runCatching {
            val tom = ToneGenerator(if (peloFone) AudioManager.STREAM_VOICE_CALL else AudioManager.STREAM_MUSIC, 70)
            tom.startTone(ToneGenerator.TONE_PROP_BEEP, 120)
            principal.postDelayed({ tom.release() }, 400)
        }
    }

    private fun naoEntendeu() {
        estado.text = "Não entendi. Fale de novo ou escreva o pedido."
        Voz.fala(this, "Não entendi.")
    }

    private fun paraDeOuvir() {
        val r = reconhecedor
        reconhecedor = null
        r?.destroy()
        fone?.solta()
        fone = null
    }

    private fun envia(texto: String) {
        ouvido.text = texto
        estado.text = "Enviado ao computador. As respostas são faladas assim que chegam."
        AssistenteServico.pede(this, texto)
        mostra()
    }

    // Out of sight (the screen off, another app, home): it ends, or it would be over the lock screen the next time the
    // phone wakes. What was sent goes on in the service.
    override fun onStop() {
        super.onStop()
        if (!isChangingConfigurations && !pedindoPermissao) finish()
    }

    override fun onDestroy() {
        paraDeOuvir()
        aberta = false
        if (AssistenteServico.observador != null) AssistenteServico.observador = null
        if (AssistenteServico.pendentes == 0 && !Voz.falando) Voz.encerra()
        super.onDestroy()
    }

    companion object {
        const val VER = "ver"
        private const val PERMISSAO = 41

        /** Whether the screen is open (main thread only): the voice is kept for it. */
        internal var aberta = false
    }
}
