package br.ttwwnn.keep

import android.app.ActivityManager
import android.app.AlarmManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.SystemClock

/**
 * The phone's Tailscale, on while the app is open and off once it is closed (docs/android.md, "O Tailscale abre e
 * fecha com o app"). Open: started or brought back to the front (MainActivity.onStart). Closed: out of the recents, or
 * its activity finished; another app in front or the screen off is not closing. Asked of the Tailscale app by the
 * receiver it keeps for that; one that is not ready (logged out, without the VPN's permission) tells the person itself.
 * Without it installed, nothing is done. On the main thread.
 */
internal object Tailscale {
    private const val PACOTE = "com.tailscale.ipn"
    /** How long after the app opens Tailscale is still taken to be coming up. */
    private const val SUBIDA_MS = 20 * 1000L
    private const val OLHA_MS = 1000L
    /** Not up this long after it was asked to: asked once more. */
    private const val REPETE_MS = 8 * 1000L

    private val manejo = Handler(Looper.getMainLooper())
    @Volatile
    private var abertoEm = 0L
    private var pedidoEm = 0L
    private var ligado = false
    private var repetiu = false

    private fun instalado(contexto: Context) =
        runCatching { contexto.packageManager.getApplicationInfo(PACOTE, 0).enabled }.getOrDefault(false)

    /** To a stopped Tailscale too (never opened since installed, or put to sleep by the phone's maker). */
    private fun manda(contexto: Context, acao: String) = contexto.sendBroadcast(
        Intent("$PACOTE.$acao").setClassName(PACOTE, "$PACOTE.IPNReceiver")
            .addFlags(Intent.FLAG_INCLUDE_STOPPED_PACKAGES or Intent.FLAG_RECEIVER_FOREGROUND)
    )

    private fun pede(contexto: Context) {
        pedidoEm = SystemClock.elapsedRealtime()
        manda(contexto, "CONNECT_VPN")
    }

    fun abriu(activity: MainActivity) {
        val contexto = activity.applicationContext
        if (!instalado(contexto)) return
        Depuracao.liga(contexto)
        abertoEm = SystemClock.elapsedRealtime()
        ligado = enderecoDaTailscale(contexto) != null
        repetiu = false
        if (!ligado) pede(contexto)
        manejo.removeCallbacksAndMessages(null)
        manejo.postDelayed({ confere(contexto) }, OLHA_MS)
        // Refused while Android does not count the app as in front yet: the alarm still sees the app closed.
        runCatching { contexto.startService(Intent(contexto, FechadoServico::class.java)) }
        contexto.getSystemService(AlarmManager::class.java).setInexactRepeating(
            AlarmManager.ELAPSED_REALTIME, abertoEm + AlarmManager.INTERVAL_FIFTEEN_MINUTES,
            AlarmManager.INTERVAL_FIFTEEN_MINUTES, alarme(contexto),
        )
    }

    /** For a while after the app opens: closed and opened again at once, Tailscale may still be going down from the
     *  closing, or take the two requests in the other order. */
    private fun confere(contexto: Context) {
        val agora = SystemClock.elapsedRealtime()
        val antes = ligado
        ligado = enderecoDaTailscale(contexto) != null
        if (!ligado && antes) {
            pede(contexto)
        } else if (!ligado && !repetiu && agora - pedidoEm >= REPETE_MS) {
            repetiu = true
            pede(contexto)
        }
        if (agora - abertoEm < SUBIDA_MS) manejo.postDelayed({ confere(contexto) }, OLHA_MS)
    }

    /** For a request of the assistant (Assistente.kt, in its own process): on, if it is off, and taken to be coming up
     *  from now (`sobe`). Whether this turned it on. */
    fun ligaParaOAssistente(contexto: Context): Boolean {
        if (!instalado(contexto) || enderecoDaTailscale(contexto) != null) return false
        abertoEm = SystemClock.elapsedRealtime()
        pede(contexto)
        return true
    }

    /** Whether the app is in the recents: open, for all this. */
    fun aberto(contexto: Context, naDuvida: Boolean): Boolean {
        val app = MainActivity::class.java.name
        return runCatching {
            contexto.getSystemService(ActivityManager::class.java).appTasks.any { it.taskInfo.baseActivity?.className == app }
        }.getOrDefault(naDuvida)
    }

    /** Off again once the assistant's requests are done, as when the app closes: unless the app was opened meanwhile. */
    fun desligaDoAssistente(contexto: Context) {
        if (!aberto(contexto, naDuvida = true) && instalado(contexto)) manda(contexto, "DISCONNECT_VPN")
    }

    /** How much longer Tailscale may take to come up: a connection waits for it (nucleo/src/conexao.rs, `conecta`). */
    fun sobe(): Long = if (abertoEm == 0L) 0 else (abertoEm + SUBIDA_MS - SystemClock.elapsedRealtime()).coerceAtLeast(0)

    /** Off, also when it was on before the app opened. The request is with Android once this returns: the process may
     *  end right after. */
    fun fechou(contexto: Context) {
        manejo.removeCallbacksAndMessages(null)
        // Left started, the service would be started again once the process ends, to be told of the closing then: in
        // the app opened again in between, after its request to turn Tailscale on.
        contexto.stopService(Intent(contexto, FechadoServico::class.java))
        contexto.getSystemService(AlarmManager::class.java).cancel(alarme(contexto))
        // The process may end before its two minutes are over (ControleServico.depuracao).
        Depuracao.semFio(contexto, false)
        if (instalado(contexto)) manda(contexto, "DISCONNECT_VPN")
    }

    private fun alarme(contexto: Context): PendingIntent =
        PendingIntent.getBroadcast(contexto, 0, Intent(contexto, FechadoReceptor::class.java), PendingIntent.FLAG_IMMUTABLE)
}

/**
 * Told by Android when the app leaves the recents, with the notices off too: without a service of its own, a process
 * out of sight is ended there before its activity hears of it. Not in the foreground, so it shows nothing; Android ends
 * it about a minute after the app goes out of sight when nothing else holds the process (FechadoReceptor, then).
 */
class FechadoServico : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int = START_NOT_STICKY

    override fun onTaskRemoved(rootIntent: Intent?) {
        Tailscale.fechou(this)
        stopSelf()
    }
}

/** Now and then, with the phone awake, while the app was not seen closing: whether it is still in the recents. */
class FechadoReceptor : BroadcastReceiver() {
    override fun onReceive(contexto: Context, intent: Intent) {
        if (contexto.getSystemService(ActivityManager::class.java).appTasks.isEmpty()) Tailscale.fechou(contexto)
    }
}
