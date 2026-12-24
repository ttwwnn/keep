package br.ttwwnn.keep

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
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
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.media.PlaybackParams
import android.media.ToneGenerator
import android.media.audiofx.AcousticEchoCanceler
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.PowerManager
import android.os.SystemClock
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import android.util.Log
import android.view.WindowManager
import androidx.annotation.ChecksSdkIntAtLeast
import androidx.annotation.RequiresApi
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.text.Normalizer
import java.util.Locale
import kotlin.math.sqrt

/*
 * The phone's assistant (docs/android.md, "Assistente do celular"). The app is one of Android's digital assistants (the
 * role android.app.role.ASSISTANT, for which an exported activity of ACTION_ASSIST qualifies), and takes the voice
 * button of a Bluetooth headset (ACTION_VOICE_COMMAND: HFP's AT+BVRA) and the long press on its media button with the
 * screen locked (ACTION_VOICE_SEARCH_HANDS_FREE); never ACTION_WEB_SEARCH. Nothing is drawn: the button only listens
 * (in Brazilian Portuguese, through the headset's microphone when one is connected), what was heard goes to the first
 * paired computer with a command for it (`keep ia assistente` there), and each answer is played in the headset as soon
 * as it comes: the audio the command sent with it, or else the phone's voice, unless the answer says not to (a link, a
 * list). In the app's own process, with its key and its computers, without the page.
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
        /** `audio`: the answer already spoken, as the command sent it; null when it sent none. */
        fun resposta(texto: String, voz: Boolean, audio: ByteArray?)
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

/** What the assistant says, one thing at a time and in order: an answer's audio (a file, deleted once played) or a text
 *  for the phone's voice (TextToSpeech in Brazilian Portuguese), as an assistant's sound: the music lowers meanwhile.
 *  On the main thread. */
internal object Voz {
    private var tts: TextToSpeech? = null
    private var pronta = false
    private val fila = ArrayDeque<Any>()
    private var atual: Any? = null
    private var tocador: MediaPlayer? = null
    private var foco: AudioFocusRequest? = null
    private var audio: AudioManager? = null
    private var app: Context? = null
    private val principal = Handler(Looper.getMainLooper())

    /** As the person hears the audios of WhatsApp, the voice's pitch kept (pedido de 24/12/2026). */
    private const val VELOCIDADE = 2f

    /** Changed by `cala`: the end of what was said before it, told late, is not the end of what is said after. */
    private var vez = 0

    /** Told when nothing is left to say. */
    var calou: (() -> Unit)? = null

    val falando: Boolean get() = atual != null || fila.isNotEmpty()

    private val atributos: AudioAttributes = AudioAttributes.Builder()
        .setUsage(if (Build.VERSION.SDK_INT >= 26) AudioAttributes.USAGE_ASSISTANT else AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        .build()

    /** With the headset's microphone open, its music is suspended and what it plays is the call's: the greeting goes so. */
    private val atributosDaChamada: AudioAttributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        .build()

    /** What is said goes as a call's: with the headset's microphone open, or a microphone open under what is said. */
    var comoChamada = false

    /** Nothing is said until `segue`: the microphone opens first (AssistenteServico.abrePorBaixo). */
    private var esperando = false

    fun espera() {
        esperando = true
    }

    fun segue() {
        esperando = false
        if (atual == null && fila.isNotEmpty()) proximo()
    }

    /** The phone's own fixed phrases, and the failures of the computer (nucleo/src/assistente.rs), recorded in the Bia's
     *  voice (pedido de 21/12/2026: the phone's voice is another), without the silence the recording ends in: the
     *  microphone opened only after it. */
    private val gravadas = mapOf(
        "Oi. Tô te ouvindo." to R.raw.saudacao,
        "Não entendi." to R.raw.nao_entendi,
        "Destrave o celular ou use o seu fone." to R.raw.destrave_celular,
        "O reconhecimento de voz falhou." to R.raw.voz_falhou,
        "Permita o microfone ao Keep para usar o assistente." to R.raw.sem_microfone,
        "Este celular não reconhece voz." to R.raw.sem_reconhecimento,
        "O assistente falhou neste celular." to R.raw.assistente_falhou,
        "O assistente não está configurado no computador." to R.raw.pc_sem_assistente,
        "Atualize o Keep do computador para usar o assistente." to R.raw.pc_keep_antigo,
        "Não consegui falar com o computador." to R.raw.pc_longe,
        "Nenhum computador está pareado com este celular." to R.raw.pc_sem_par,
        "O computador não respondeu a tempo." to R.raw.pc_sem_resposta,
        "O assistente do computador passou de cinco minutos." to R.raw.pc_prazo,
        "O assistente do computador falhou." to R.raw.pc_falhou,
        "A conexão com o computador caiu." to R.raw.pc_caiu,
    )

    /** A recorded phrase, copied to a file of its own (what is played is deleted); the phone's voice for any other. */
    fun fala(contexto: Context, texto: String) = poe(contexto, gravada(contexto, texto) ?: texto)

    private fun gravada(contexto: Context, texto: String): File? = gravadas[texto]?.let { id ->
        runCatching {
            File.createTempFile("frase", ".ogg", contexto.cacheDir).apply {
                contexto.resources.openRawResource(id).use { entrada -> outputStream().use { entrada.copyTo(it) } }
            }
        }.getOrNull()
    }

    fun toca(contexto: Context, arquivo: File) = poe(contexto, arquivo)

    private fun poe(contexto: Context, item: Any) {
        app = contexto.applicationContext
        fila.addLast(item)
        if (atual == null && !esperando) proximo()
    }

    private fun proximo() {
        val c = app ?: return
        val item = fila.removeFirstOrNull()
        atual = item
        if (item == null) {
            largaFoco()
            calou?.invoke()
            return
        }
        pedeFoco(c)
        when (item) {
            is File -> tocaArquivo(item)
            is String -> diz(c, item)
        }
    }

    private fun acabou(v: Int) {
        if (v != vez) return
        (atual as? File)?.delete()
        tocador?.release()
        tocador = null
        atual = null
        proximo()
    }

    private fun tocaArquivo(arquivo: File) {
        val v = vez
        try {
            tocador = MediaPlayer().apply {
                setAudioAttributes(if (comoChamada) atributosDaChamada else atributos)
                setDataSource(arquivo.path)
                setOnCompletionListener { principal.post { acabou(v) } }
                setOnErrorListener { _, _, _ -> principal.post { acabou(v) }; true }
                prepare()
                runCatching { playbackParams = PlaybackParams().setSpeed(VELOCIDADE) }
                start()
            }
        } catch (e: Exception) {
            Log.w("keep", "assistente: o áudio da resposta não tocou ($e)")
            acabou(v)
        }
    }

    private fun diz(contexto: Context, texto: String) {
        val t = tts
        if (t == null) {
            pronta = false
            tts = TextToSpeech(contexto) { status ->
                principal.post {
                    val agora = tts
                    if (status == TextToSpeech.SUCCESS && agora != null) {
                        prepara(agora)
                        pronta = true
                        (atual as? String)?.let { fala(agora, it) }
                    } else {
                        // No voice on the phone: this is skipped, and the next text tries again.
                        agora?.shutdown()
                        tts = null
                        if (atual is String) acabou(vez)
                    }
                }
            }
            return
        }
        if (!pronta) return
        if (fala(t, texto) != TextToSpeech.SUCCESS) acabou(vez)
    }

    private fun fala(t: TextToSpeech, texto: String): Int {
        t.setAudioAttributes(if (comoChamada) atributosDaChamada else atributos)
        return t.speak(texto, TextToSpeech.QUEUE_FLUSH, null, vez.toString())
    }

    private fun prepara(t: TextToSpeech) {
        t.setLanguage(Locale.forLanguageTag("pt-BR"))
        t.setSpeechRate(VELOCIDADE)
        t.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
            override fun onStart(id: String?) {}
            override fun onDone(id: String?) = fim(id)
            @Deprecated("Deprecated in Java")
            override fun onError(id: String?) = fim(id)
            override fun onStop(id: String?, interrompida: Boolean) = fim(id)
            private fun fim(id: String?) {
                principal.post { id?.toIntOrNull()?.let { if (atual is String) acabou(it) } }
            }
        })
    }

    /** Quiet at once: what is being said and what waits to be. */
    fun cala() {
        vez++
        esperando = false
        fila.forEach { (it as? File)?.delete() }
        fila.clear()
        (atual as? File)?.delete()
        atual = null
        tts?.stop()
        tocador?.release()
        tocador = null
        largaFoco()
        calou?.invoke()
    }

    /** The engine let go: nothing of the assistant is running any more. */
    fun encerra() {
        cala()
        tts?.shutdown()
        tts = null
        pronta = false
    }

    private fun pedeFoco(contexto: Context) {
        if (Build.VERSION.SDK_INT < 26 || foco != null) return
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
 * What the person is saying, across the recognizer's segments or rounds, and until when it is waited for. A segment
 * ends at a short pause, with the person still speaking (22/12/2026): the speech is over only after PAUSA with no new
 * word and no voice. The voice counts apart, for the words come late, or not at all, while one speaks (23/12/2026: the
 * answer came over the speech); noise is not told from voice, so alone it holds for TOLERANCIA at most. The times are
 * SystemClock.elapsedRealtime's.
 */
internal class Fala(private val inicio: Long, private val espera: Long = ESPERA) {
    private val ditas = mutableListOf<String>()
    private var parcial = ""
    private var palavra = 0L
    private var voz = 0L

    val texto: String get() = (ditas + parcial).filter { it.isNotEmpty() }.joinToString(" ")

    /** The segment's words so far. */
    fun parcial(palavras: String, agora: Long) {
        if (palavras.isEmpty() || palavras == parcial) return
        parcial = palavras
        palavra = agora
    }

    /** The segment ended, with its words or with none (the ones it had said so far stand). */
    fun fimDoTrecho(palavras: String, agora: Long) {
        // A recognizer that tells no words before the end.
        if (parcial.isEmpty() && palavras.isNotEmpty()) palavra = agora
        ditas += palavras.ifEmpty { parcial }
        parcial = ""
    }

    fun voz(agora: Long) {
        voz = agora
    }

    /** When it is over, if nothing more is heard. */
    fun prazo(): Long {
        val semVoz = if (texto.isEmpty()) inicio + espera else palavra + PAUSA
        return maxOf(semVoz, minOf(voz + PAUSA, semVoz + TOLERANCIA)).coerceAtMost(inicio + LIMITE)
    }

    companion object {
        const val PAUSA = 3_000L
        /** For the first word. */
        const val ESPERA = 10_000L
        /** After an answer: who has more to say says it soon, and the microphone is not left open (pedido de 23/12/2026). */
        const val ESPERA_SEGUINDO = 6_000L
        const val TOLERANCIA = 6_000L
        /** So the microphone never stays open (21/12/2026: it did, with no way to close it). */
        const val LIMITE = 300_000L
    }
}

/**
 * What the assistant is saying, to tell it from the person in what a microphone open under it hears (pedido de
 * 24/12/2026: to interrupt it by speaking). Android takes most of it out of the sound; what is left comes as words of
 * its text, in its order, some of them misheard.
 */
internal class Eco {
    private val dela = mutableListOf<String>()
    private var pares = emptySet<List<String>>()
    private var trios = emptySet<List<String>>()
    /** How many of the words heard were the assistant's when the person interrupted. */
    private var corte = 0

    fun soma(texto: String) {
        dela += palavras(texto).map(::simples)
        pares = dela.windowed(2).toSet()
        trios = dela.windowed(3).toSet()
    }

    /** Whether the person speaks: `minimo` words that are not the assistant's, and not a few misheard among many of
     *  its own; or one that asks it to stop. */
    fun interrompeu(ouvido: String, minimo: Int): Boolean {
        val o = palavras(ouvido).map(::simples)
        val inicio = (o.size - 3 downTo 0).firstOrNull { o.subList(it, it + 3) in trios }?.plus(3) ?: 0
        val dele = (inicio until o.size).filter { i ->
            val par = (i > 0 && o.subList(i - 1, i + 1) in pares) || (i + 1 < o.size && o.subList(i, i + 2) in pares)
            // At the ends, a word of the assistant's has its pair cut off.
            !par && !((i == inicio || i == o.size - 1) && o[i] in dela)
        }
        val sim = dele.any { o[it] in PARADAS } || (dele.size >= minimo && dele.size * 2 >= o.size - inicio)
        if (sim) corte = inicio
        return sim
    }

    /** What was heard, without the assistant's words it begins with. */
    fun semEla(ouvido: String): String {
        val ditas = palavras(ouvido)
        val o = ditas.map(::simples)
        var fim = corte
        var i = corte
        // Its words go on, with two misheard in between at most.
        while (i <= fim + 2 && i + 3 <= o.size) {
            if (o.subList(i, i + 3) in trios) fim = i + 3
            i++
        }
        return ditas.drop(fim).joinToString(" ")
    }

    companion object {
        private val PARADAS = setOf("para", "pare", "parar", "espera", "espere", "pera", "chega", "calma", "bia")

        private fun palavras(texto: String) = texto.split(Regex("\\s+")).filter { simples(it).isNotEmpty() }

        /** Without case, accents or punctuation. */
        private fun simples(palavra: String): String {
            val s = Normalizer.normalize(palavra.lowercase(), Normalizer.Form.NFD).filter { it.isLetterOrDigit() }
            // The recognizer writes them out.
            return if (s == "pra" || s == "pro") "para" else s
        }
    }
}

/** Whether someone speaks, by how much louder than the quiet around it a piece of the microphone's sound is. */
internal class Volume {
    private var piso = Double.MAX_VALUE

    fun temVoz(som: ShortArray, n: Int): Boolean {
        if (n <= 0) return false
        var soma = 0.0
        for (i in 0 until n) soma += som[i].toDouble() * som[i]
        val altura = sqrt(soma / n)
        // The quietest so far, rising slowly for a place that got louder.
        piso = minOf(altura, piso * 1.005)
        return altura > maxOf(piso * 3, 300.0)
    }
}

/**
 * The microphone, open once for the whole of a speech, and its sound handed to the recognizer: opened by the recognizer,
 * it closes at every short pause and opens again, with a sound each time and the words in between lost (23/12/2026).
 * `novoTrecho` gives where the recognizer reads from; what is said until it reads waits there (2 s of it). `semEco`: a
 * call's microphone, without what the phone itself is playing.
 */
@RequiresApi(33)
private class Microfone(contexto: Context, peloFone: Boolean, semEco: Boolean, private val ouviuVoz: () -> Unit) {
    private val gravador = @SuppressLint("MissingPermission") AudioRecord.Builder()
        .setAudioSource(if (semEco) MediaRecorder.AudioSource.VOICE_COMMUNICATION else MediaRecorder.AudioSource.VOICE_RECOGNITION)
        .setAudioFormat(
            AudioFormat.Builder().setSampleRate(TAXA).setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                .setChannelMask(AudioFormat.CHANNEL_IN_MONO).build()
        )
        .setBufferSizeInBytes(TAXA * 2)
        .build()
    private var leitura: ParcelFileDescriptor? = null
    private var escrita: ParcelFileDescriptor? = null
    private var aberto = true
    private val filtro = if (semEco) runCatching { AcousticEchoCanceler.create(gravador.audioSessionId)?.apply { enabled = true } }.getOrNull() else null

    init {
        if (peloFone) {
            contexto.getSystemService(AudioManager::class.java).getDevices(AudioManager.GET_DEVICES_INPUTS)
                .firstOrNull { it.type == AudioDeviceInfo.TYPE_BLUETOOTH_SCO || it.type == AudioDeviceInfo.TYPE_BLE_HEADSET }
                ?.let { gravador.preferredDevice = it }
        }
        try {
            gravador.startRecording()
            check(gravador.recordingState == AudioRecord.RECORDSTATE_RECORDING) { "o microfone não abriu" }
        } catch (e: Exception) {
            filtro?.release()
            gravador.release()
            throw e
        }
        Thread(::grava).start()
    }

    private fun grava() {
        val volume = Volume()
        val som = ShortArray(TAXA / 10)
        val bytes = ByteBuffer.allocate(som.size * 2).order(ByteOrder.nativeOrder())
        while (true) {
            val n = gravador.read(som, 0, som.size)
            synchronized(this) {
                if (!aberto || n < 0) {
                    filtro?.release()
                    gravador.release()
                    return
                }
                bytes.clear()
                bytes.asShortBuffer().put(som, 0, n)
                bytes.limit(n * 2)
                // Full, or left by the recognizer: this piece is lost, never the microphone held.
                escrita?.let { try { Os.write(it.fileDescriptor, bytes) } catch (e: ErrnoException) { } }
            }
            if (volume.temVoz(som, n)) ouviuVoz()
        }
    }

    @Synchronized
    fun novoTrecho(): ParcelFileDescriptor {
        fechaTrecho()
        val (le, escreve) = ParcelFileDescriptor.createPipe()
        Os.fcntlInt(escreve.fileDescriptor, OsConstants.F_SETFL, OsConstants.O_NONBLOCK)
        leitura = le
        escrita = escreve
        return le
    }

    private fun fechaTrecho() {
        escrita?.close()
        leitura?.close()
        escrita = null
        leitura = null
    }

    @Synchronized
    fun fecha() {
        aberto = false
        fechaTrecho()
        // The reading returns, and the thread lets the microphone go.
        runCatching { gravador.stop() }
    }

    companion object {
        const val TAXA = 16_000
    }
}

/**
 * A press of the assistant's button, to the end: the listening, the request on its way and its answers, and after the
 * last is played the listening again, as in a conversation (pedido de 23/12/2026), until nothing more is said or the
 * notification is dismissed. A foreground service with the microphone, started while the button's activity is in front (Android lets
 * the microphone be used only so), so it goes on with the screen off or locked, and the CPU awake while it waits
 * (5 minutes and a half at most). A press during the speech quiets it and listens again; the request before goes on,
 * and its answers still come. Tailscale, off with the app closed (Tailscale.kt), is turned on for the conversation and off
 * again after, unless the app was opened meanwhile. Its notification says only what it is doing, never what was asked
 * or answered.
 */
class AssistenteServico : Service() {
    private val principal = Handler(Looper.getMainLooper())
    private var acordado: PowerManager.WakeLock? = null
    private var ligouTailscale = false
    private var reconhecedor: SpeechRecognizer? = null
    private var fone: Fone? = null
    private var microfone: Microfone? = null
    private var ouvindo = false
    /** What the assistant is saying, while a microphone is open under it (or opening) for the person to interrupt. */
    private var eco: Eco? = null
    /** What came for a request before while the person speaks again: said when they are done. */
    private val guardadas = mutableListOf<() -> Unit>()
    /** The recognizer's own sounds are kept quiet (the media's volume, muted by this). */
    private var emudeceu = false
    private var pendentes = 0
    /** Changed at each press: what a press waits for (the greeting's end) is not for the press after it. */
    private var toque = 0
    /** The last request was answered: once it is all played, the person is listened to again. */
    private var respondida = false
    /** Dismissed (the notification, the volume button), or the assistant said the conversation is over: no more listening
     *  until the next press, also after an answer still to come. */
    private var dispensada = false
    /** Begun with the phone unlocked, the conversation goes on when the screen locks by itself. */
    private var destravado = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        ativo = true
        Voz.calou = { terminaSeAcabou() }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == PARA) {
            dispensa()
            return START_NOT_STICKY
        }
        val peloVolume = intent?.getBooleanExtra(CALADA, false) == true
        // The volume button that calls also sends away (pedido de 23/12/2026); the service is in front already.
        if (peloVolume && conversando() && !dispensada) {
            dispensa()
            return START_NOT_STICKY
        }
        poeNaFrente()
        dispensada = false
        destravado = !travado()
        ouve(saudacao = !peloVolume)
        return START_NOT_STICKY
    }

    private fun travado() = getSystemService(KeyguardManager::class.java).isDeviceLocked

    /** The notification dismissed, its "Parar", or the volume button again: the microphone closes, what was heard is not sent, and what is being
     *  said stops. A request already with the computer goes on there, and its answer still plays. */
    private fun dispensa() {
        dispensada = true
        respondida = false
        toque++
        paraDeOuvir()
        Voz.cala()
        depoisDeOuvir()
    }

    private fun pode(permissao: String) =
        ContextCompat.checkSelfPermission(this, permissao) == PackageManager.PERMISSION_GRANTED

    /** `seguindo`: after an answer, without a press. Silence then is the end of the conversation, not a failure. */
    private fun ouve(saudacao: Boolean, seguindo: Boolean = false) {
        paraDeOuvir()
        desemudece.run()
        ouvindo = true
        respondida = false
        // A press during the speech quiets it: the person is about to speak.
        Voz.cala()
        when {
            // Whoever holds the locked phone is not the person: only through a headset, paired with it unlocked.
            travado() && !(seguindo && destravado) && !Fone(this).temFone() ->
                naoOuve("Destrave o celular ou use o seu fone.")
            !pode(Manifest.permission.RECORD_AUDIO) -> naoOuve("Permita o microfone ao Keep para usar o assistente.")
            !SpeechRecognizer.isRecognitionAvailable(this) -> naoOuve("Este celular não reconhece voz.")
            else -> {
                avisa("Ouvindo.")
                // The microphone first, and the greeting, recorded in the Bia's voice, a second after the button at least
                // (pedido de 22/12/2026); the listening starts at its end, so the recognizer does not hear it.
                val vez = ++toque
                val apertou = SystemClock.elapsedRealtime()
                val f = Fone(this)
                fone = f
                f.liga {
                    Voz.comoChamada = f.ligado
                    // Without the greeting, a beep says when to speak; after an answer, its end does.
                    if (!saudacao) return@liga escuta(f, seguindo, comBipe = !seguindo)
                    principal.postDelayed({
                        if (vez == toque && fone === f) {
                            Voz.fala(this, "Oi. Tô te ouvindo.")
                            depoisDaFala { if (vez == toque && fone === f) escuta(f, seguindo, comBipe = false) }
                        }
                    }, (apertou + ANTES_DA_SAUDACAO - SystemClock.elapsedRealtime()).coerceAtLeast(0))
                }
            }
        }
    }

    private fun depoisDaFala(segue: () -> Unit) {
        if (Voz.falando) principal.postDelayed({ depoisDaFala(segue) }, 100) else segue()
    }

    private fun naoOuve(fala: String) {
        ouvindo = false
        Voz.fala(this, fala)
        depoisDeOuvir()
    }

    /** Once the recognizer's last sound is over: what waited for the person to finish, and `segue`. */
    private fun depoisDeOuvir(segue: () -> Unit = {}) {
        val vez = toque
        principal.postDelayed({
            if (vez != toque || ouvindo) return@postDelayed
            desemudece.run()
            val esperavam = guardadas.toList()
            guardadas.clear()
            esperavam.forEach { it() }
            segue()
            terminaSeAcabou()
        }, SOM_DO_FIM)
    }

    private fun naVez(diz: () -> Unit) {
        if (ouvindo || guardadas.isNotEmpty()) guardadas += diz else diz()
    }

    /** The recognizer sounds at each opening and closing, and Android has no way to ask it not to. */
    private fun emudece() {
        val a = getSystemService(AudioManager::class.java)
        if (emudeceu || a.isStreamMute(AudioManager.STREAM_MUSIC)) return
        emudeceu = runCatching { a.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_MUTE, 0) }.isSuccess
    }

    private val desemudece = Runnable {
        if (emudeceu) runCatching {
            getSystemService(AudioManager::class.java).adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_UNMUTE, 0)
        }
        emudeceu = false
    }

    /** Whether a microphone may open under an answer: not over a call, nor for whoever holds the locked phone. */
    @ChecksSdkIntAtLeast(api = 33)
    private fun daParaInterromper() = Build.VERSION.SDK_INT >= 33 && !recusaSom && pode(Manifest.permission.RECORD_AUDIO) &&
        SpeechRecognizer.isRecognitionAvailable(this) && (!travado() || destravado || Fone(this).temFone()) &&
        getSystemService(AudioManager::class.java).mode == AudioManager.MODE_NORMAL

    /** The microphone under an answer, before it is said. */
    @RequiresApi(33)
    private fun abrePorBaixo(dela: Eco) {
        val f = Fone(this)
        fone = f
        f.liga {
            if (f.ligado || f.vivaVoz()) {
                Voz.comoChamada = true
                escuta(f, seguindo = true, comBipe = false, dela)
            } else {
                paraDeOuvir()
            }
            Voz.segue()
        }
    }

    /** `dela`: opened under what the assistant says. The person speaks when it is over, or interrupts it. */
    private fun escuta(f: Fone, seguindo: Boolean, comBipe: Boolean, dela: Eco? = null) {
        if (fone !== f) return
        val r = SpeechRecognizer.createSpeechRecognizer(this)
        reconhecedor = r
        var fala = Fala(SystemClock.elapsedRealtime(), if (seguindo) Fala.ESPERA_SEGUINDO else Fala.ESPERA)
        var trocou = false
        var surdo = false
        var vozes = 0
        // The recognizer may refuse the sound given to it: it opens the microphone itself then, round after round.
        var m = if (Build.VERSION.SDK_INT >= 33 && !recusaSom) {
            runCatching { Microfone(this, f.ligado, semEco = dela != null) { principal.post { fala.voz(SystemClock.elapsedRealtime()); vozes++ } } }
                .onFailure { Log.w("keep", "assistente: o microfone não abriu aqui ($it)") }.getOrNull()
        } else null
        microfone = m
        // The answer is said all the same, and the person is listened to after it.
        if (dela != null && m == null) return paraDeOuvir()
        Log.i("keep", "assistente: ouvindo, ${if (m != null) "microfone do Keep" else "microfone do reconhecedor"}${if (dela != null) ", por baixo da fala" else ""}")

        fun ouve() {
            val pedido = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE, "pt-BR")
                .putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
                .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                .putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, packageName)
            val som = m
            if (Build.VERSION.SDK_INT >= 33 && som != null) {
                pedido.putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, som.novoTrecho())
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT, 1)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING, AudioFormat.ENCODING_PCM_16BIT)
                    .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, Microfone.TAXA)
                    // One session, its pauses told as segments, until the sound ends.
                    .putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_AUDIO_SOURCE)
            }
            r.startListening(pedido)
        }
        fun semSomDado(porque: String) {
            Log.w("keep", "assistente: o reconhecedor não ouviu o som dado ($porque)")
            trocou = true
            if (Build.VERSION.SDK_INT >= 33) m?.fecha()
            m = null
            microfone = null
        }
        fun acaba() {
            paraDeOuvir()
            val texto = dela?.semEla(fala.texto) ?: fala.texto
            if (texto.isNotEmpty()) envia(texto)
            // Heard only by the recognizer's own microphone: the sound is no longer given to it while the app lives.
            if (trocou && texto.isNotEmpty()) recusaSom = true
            depoisDeOuvir { if (texto.isEmpty() && !seguindo) Voz.fala(this, "Não entendi.") }
        }
        val confere = object : Runnable {
            override fun run() {
                if (reconhecedor !== r) return
                if (dela != null && !ouvindo) {
                    val interrompeu = dela.interrompeu(fala.texto, if (f.ligado) 2 else 3)
                    if (!interrompeu && Voz.falando) {
                        principal.postDelayed(this, 100)
                        return
                    }
                    // Said, with more to come, or the conversation over (or the recognizer failed under it): the microphone
                    // is not left open.
                    if (!interrompeu && (surdo || pendentes > 0 || !respondida)) {
                        paraDeOuvir()
                        return depoisDeOuvir()
                    }
                    ouvindo = true
                    respondida = false
                    vozes = 0
                    if (interrompeu) {
                        Log.i("keep", "assistente: interrompida")
                        dispensada = false
                        Voz.cala()
                    } else {
                        val ouviuEla = fala.texto.isNotEmpty()
                        fala = Fala(SystemClock.elapsedRealtime(), Fala.ESPERA_SEGUINDO)
                        if (ouviuEla) {
                            r.cancel()
                            ouve()
                        }
                    }
                    avisa("Ouvindo.")
                }
                if (SystemClock.elapsedRealtime() >= fala.prazo()) return acaba()
                // Three seconds of voice (pieces of 100 ms) and not a word: it reads nothing, and does not say so.
                if (m != null && fala.texto.isEmpty() && vozes >= 30) {
                    r.cancel()
                    semSomDado("nenhuma resposta")
                    ouve()
                }
                principal.postDelayed(this, 100)
            }
        }
        fun palavras(b: Bundle?) = b?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.trim().orEmpty()
        r.setRecognitionListener(object : RecognitionListener {
            private var pronto = false

            override fun onReadyForSpeech(params: Bundle?) {
                if (pronto) return
                pronto = true
                if (!comBipe) return
                bipe(f.ligado)
                principal.postDelayed({ if (reconhecedor === r) emudece() }, 300)
            }

            override fun onBeginningOfSpeech() = fala.voz(SystemClock.elapsedRealtime())
            override fun onRmsChanged(rmsdB: Float) {}
            override fun onBufferReceived(buffer: ByteArray?) {}
            override fun onEndOfSpeech() {}
            override fun onEvent(tipo: Int, params: Bundle?) {}

            override fun onPartialResults(parciais: Bundle?) {
                if (reconhecedor === r) fala.parcial(palavras(parciais), SystemClock.elapsedRealtime())
            }

            override fun onSegmentResults(trecho: Bundle) {
                if (reconhecedor === r) fala.fimDoTrecho(palavras(trecho), SystemClock.elapsedRealtime())
            }

            override fun onEndOfSegmentedSession() = fimDaVolta("")

            override fun onResults(resultados: Bundle?) = fimDaVolta(palavras(resultados))

            /** The recognizer stopped with the person perhaps still speaking: it listens again. */
            private fun fimDaVolta(ditas: String) {
                if (reconhecedor !== r) return
                fala.fimDoTrecho(ditas, SystemClock.elapsedRealtime())
                // A second of voice and no word (pieces of 100 ms).
                if (m != null && fala.texto.isEmpty() && vozes >= 10 && ouvindo) semSomDado("voz sem nenhuma palavra")
                ouve()
            }

            override fun onError(erro: Int) {
                if (reconhecedor !== r) return
                when {
                    erro == SpeechRecognizer.ERROR_NO_MATCH || erro == SpeechRecognizer.ERROR_SPEECH_TIMEOUT -> fimDaVolta("")
                    // What was heard before it failed goes.
                    fala.texto.isNotEmpty() && ouvindo -> acaba()
                    // Under the answer: it is said to the end, where it goes, and the person is listened to after it.
                    !ouvindo -> {
                        surdo = true
                        if (Build.VERSION.SDK_INT >= 33) m?.fecha()
                    }
                    m != null -> {
                        semSomDado("erro $erro")
                        ouve()
                    }
                    else -> {
                        paraDeOuvir()
                        depoisDeOuvir {
                            Voz.fala(
                                this@AssistenteServico,
                                if (erro == SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS) "Permita o microfone ao Keep para usar o assistente."
                                else "O reconhecimento de voz falhou.",
                            )
                        }
                    }
                }
            }
        })
        if (!comBipe) emudece()
        ouve()
        confere.run()
    }

    /** A short tone that says the listening began, in the headset when it hears. */
    private fun bipe(peloFone: Boolean) {
        runCatching {
            val tom = ToneGenerator(if (peloFone) AudioManager.STREAM_VOICE_CALL else AudioManager.STREAM_MUSIC, 70)
            tom.startTone(ToneGenerator.TONE_PROP_BEEP, 120)
            principal.postDelayed({ tom.release() }, 400)
        }
    }

    private fun paraDeOuvir() {
        val r = reconhecedor
        reconhecedor = null
        r?.destroy()
        if (Build.VERSION.SDK_INT >= 33) microfone?.fecha()
        microfone = null
        fone?.solta()
        fone = null
        Voz.comoChamada = false
        eco = null
        ouvindo = false
    }

    /** What was heard, to the computers. */
    private fun envia(texto: String) {
        pendentes++
        segura()
        avisa("Esperando a resposta do computador.")
        val pasta = dataDir.absolutePath
        val cache = cacheDir
        AssistenteNativo.contexto = applicationContext
        Thread {
            val ouvinte = object : AssistenteNativo.Ouvinte {
                override fun resposta(texto: String, voz: Boolean, audio: ByteArray?) {
                    if (!voz && texto == FIM) {
                        // Said of a request before, with the person speaking again, it is not of this one.
                        principal.post { if (!ouvindo) { dispensada = true; respondida = false } }
                        return
                    }
                    val arquivo = audio?.let { a ->
                        runCatching { File.createTempFile("resposta", ".audio", cache).apply { writeBytes(a) } }.getOrNull()
                    }
                    principal.post { naVez { recebe(texto, voz, arquivo) } }
                }

                override fun falha(fala: String?, detalhe: String) {
                    principal.post { naVez { falhou(fala, detalhe) } }
                }
            }
            try {
                AssistenteNativo.pede(pasta, texto, ouvinte)
            } catch (e: Throwable) {
                principal.post { naVez { falhou("O assistente falhou neste celular.", e.toString()) } }
            }
            principal.post {
                pendentes--
                terminaSeAcabou()
            }
        }.start()
    }

    private fun recebe(texto: String, voz: Boolean, audio: File?) {
        respondida = !dispensada
        val nova = if (respondida && (audio != null || voz) && eco == null && !Voz.falando && daParaInterromper()) Eco() else null
        if (nova != null) {
            eco = nova
            Voz.espera()
        }
        if (audio != null || voz) eco?.soma(texto)
        when {
            audio != null -> Voz.toca(this, audio)
            voz -> Voz.fala(this, texto)
        }
        if (Voz.falando) avisa("Falando a resposta.")
        nova?.let(::abrePorBaixo)
    }

    private fun falhou(fala: String?, detalhe: String) {
        Log.w("keep", "assistente: $detalhe")
        respondida = false
        if (fala != null) Voz.fala(this, fala)
    }

    /** Held until the conversation ends (onDestroy); asked again at each request, for its time. */
    private fun segura() {
        val c = acordado ?: getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "keep:assistente").apply {
            setReferenceCounted(false)
            acordado = this
        }
        c.acquire(6 * 60 * 1000L)
        if (Tailscale.ligaParaOAssistente(this)) ligouTailscale = true
    }

    private fun solta() {
        acordado?.let { if (it.isHeld) it.release() }
        acordado = null
        if (ligouTailscale) Tailscale.desligaDoAssistente(this)
        ligouTailscale = false
    }

    private fun conversando() = ouvindo || eco != null || pendentes > 0 || guardadas.isNotEmpty() || Voz.falando

    private fun terminaSeAcabou() {
        if (conversando()) return
        if (respondida) return ouve(saudacao = false, seguindo = true)
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onDestroy() {
        ativo = false
        paraDeOuvir()
        desemudece.run()
        solta()
        Voz.calou = null
        Voz.encerra()
        super.onDestroy()
    }

    private fun aviso(texto: String) = NotificationCompat.Builder(this, CANAL)
        .setSmallIcon(R.drawable.ic_aviso)
        .setContentTitle("Assistente do Keep")
        .setContentText(texto)
        .setOngoing(true)
        .setSilent(true)
        .setPriority(NotificationCompat.PRIORITY_LOW)
        .setDeleteIntent(para())
        // Android keeps it from being dismissed over the lock screen, and before Android 14.
        .addAction(0, "Parar", para())
        .build()

    private fun para(): PendingIntent = PendingIntent.getService(
        this, 0, Intent(this, AssistenteServico::class.java).setAction(PARA), PendingIntent.FLAG_IMMUTABLE,
    )

    /** In front with the microphone when it may listen; only for the voice otherwise (without the microphone permission,
     *  Android refuses a service of the microphone). */
    private fun poeNaFrente() {
        if (Build.VERSION.SDK_INT >= 26) {
            getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CANAL, "Assistente", NotificationManager.IMPORTANCE_LOW).apply {
                    description = "Enquanto o assistente ouve, espera a resposta do computador e a fala."
                }
            )
        }
        val microfone = pode(Manifest.permission.RECORD_AUDIO)
        val tipo = when {
            Build.VERSION.SDK_INT >= 34 && microfone ->
                ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE or ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
            Build.VERSION.SDK_INT >= 34 -> ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
            Build.VERSION.SDK_INT >= 30 && microfone -> ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            else -> 0
        }
        try {
            ServiceCompat.startForeground(this, ID, aviso("Ouvindo."), tipo)
        } catch (e: SecurityException) {
            // The microphone refused (the button's activity was not in front): the recognizer says so when it fails.
            Log.w("keep", "assistente: sem o microfone em primeiro plano ($e)")
            val semMicrofone = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0
            ServiceCompat.startForeground(this, ID, aviso("Ouvindo."), semMicrofone)
        }
    }

    @SuppressLint("MissingPermission")
    private fun avisa(texto: String) {
        runCatching { getSystemService(NotificationManager::class.java).notify(ID, aviso(texto)) }
    }

    companion object {
        private const val ID = 7
        private const val CANAL = "assistente"
        private const val ANTES_DA_SAUDACAO = 1_000L
        /** The recognizer's closing sound, more or less. */
        private const val SOM_DO_FIM = 350L
        private const val CALADA = "calada"
        private const val PARA = "para"
        /** The answer, never spoken, with which the computer's command ends the conversation. */
        private const val FIM = "[fim]"

        /** The recognizer did not hear the sound given to it: not tried again while the app lives. */
        private var recusaSom = false

        /** Listening, waiting for the computer or speaking. */
        @Volatile
        var ativo = false
            private set

        /** A press of the button, from its activity while it is in front (an explicit intent to a service no other app
         *  reaches). */
        fun ouve(contexto: Context, calada: Boolean) {
            ContextCompat.startForegroundService(
                contexto, Intent(contexto, AssistenteServico::class.java).putExtra(CALADA, calada),
            )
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
    private var emChamada = false
    private var receptor: BroadcastReceiver? = null
    private var soltou = false

    /** Whether the microphone the recognizer hears is the headset's. */
    var ligado = false
        private set

    private fun pode(permissao: String) =
        ContextCompat.checkSelfPermission(contexto, permissao) == PackageManager.PERMISSION_GRANTED

    @SuppressLint("MissingPermission")
    fun temFone(): Boolean = if (Build.VERSION.SDK_INT >= 31) {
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
        principal.postDelayed({
            // It did not open: only what was routed as a call's goes to the headset.
            ligado = roteado
            segue()
        }, 3000)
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
                    if (d != null && runCatching { h.startVoiceRecognition(d) }.getOrDefault(false)) {
                        aparelho = d
                        esperaOMicrofone(h, d, segue)
                    } else {
                        rota(segue)
                    }
                }

                override fun onServiceDisconnected(perfil: Int) {
                    headset = null
                }
            }, BluetoothProfile.HEADSET)
        }.getOrDefault(false)
        if (!pediu) rota(segue)
    }

    /** The audio opened by the voice recognition is not told by ACTION_SCO_AUDIO_STATE_UPDATED (only what the
     *  AudioManager opened is): without this, the 3 s of `liga` were always waited in full. */
    @SuppressLint("MissingPermission")
    private fun esperaOMicrofone(h: BluetoothHeadset, d: BluetoothDevice, segue: () -> Unit) {
        if (soltou) return
        if (runCatching { h.isAudioConnected(d) }.getOrDefault(false)) return segue()
        principal.postDelayed({ esperaOMicrofone(h, d, segue) }, 100)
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

    /** Without a headset, what is said over an open microphone goes out by the speaker as a call's: the sound Android
     *  takes out of the microphone's. Never with anything else to hear by (headphones without a microphone, a headset
     *  whose microphone did not open): what goes there would come out loud. */
    @RequiresApi(31)
    fun vivaVoz(): Boolean {
        val doCelular = setOf(
            AudioDeviceInfo.TYPE_BUILTIN_EARPIECE, AudioDeviceInfo.TYPE_BUILTIN_SPEAKER,
            AudioDeviceInfo.TYPE_BUILTIN_SPEAKER_SAFE, AudioDeviceInfo.TYPE_TELEPHONY,
        )
        if (audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS).any { it.type !in doCelular }) return false
        val d = audio.availableCommunicationDevices.firstOrNull { it.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER } ?: return false
        audio.mode = AudioManager.MODE_IN_COMMUNICATION
        emChamada = true
        roteado = audio.setCommunicationDevice(d)
        return roteado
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
        if (emChamada) audio.mode = AudioManager.MODE_NORMAL
        emChamada = false
        roteado = false
        ligado = false
    }
}


/**
 * What the assistant's button opens: nothing to see. It asks for the microphone the first time (and the headset, on
 * Android 12 and later), and once in front, which is when Android lets a service take the microphone, hands the
 * listening to AssistenteServico and ends. Over the lock screen, waking the screen when it is off: an activity with
 * the screen asleep is not in front. Nothing given to it by another app is sent: only what the person says.
 */
class AssistenteActivity : Activity() {
    private var pedindo = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= 27) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        } else {
            @Suppress("DEPRECATION")
            window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
        }
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            val pedidas = mutableListOf(Manifest.permission.RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= 31) pedidas += Manifest.permission.BLUETOOTH_CONNECT
            pedindo = true
            ActivityCompat.requestPermissions(this, pedidas.toTypedArray(), PERMISSAO)
        }
    }

    override fun onRequestPermissionsResult(codigo: Int, permissoes: Array<out String>, resultados: IntArray) {
        super.onRequestPermissionsResult(codigo, permissoes, resultados)
        if (codigo == PERMISSAO) pedindo = false
    }

    override fun onResume() {
        super.onResume()
        if (pedindo) return
        // Without the microphone, the service says so.
        AssistenteServico.ouve(this, calada = referrer?.host == BOTAO_DE_VOLUME)
        finish()
    }

    companion object {
        private const val PERMISSAO = 41
        /** Button Mapper, which calls the assistant by the volume button: the phone is in the hand, and no greeting is
         *  needed (pedido de 23/12/2026). */
        private const val BOTAO_DE_VOLUME = "flar2.homebutton"
    }
}
