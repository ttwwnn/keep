package br.ttwwnn.keep

import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import java.util.UUID

/**
 * Keeps the app's process, and the watching in it (src-tauri/src/lib.rs, `vigia`), alive while the app is out of
 * sight, for the notifications of what happens in the tabs: a foreground service keeps its connections to the
 * computers open, Doze or not. A notification of its own says so, until the person takes it away. The CPU is not
 * held: the computers tell what changes over those connections, and a line that comes wakes the phone (Acordado holds
 * it awake while the line is read); the round (Ronda) wakes it now and then to see a computer gone quiet. It does
 * nothing else.
 */
class VigiaServico : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        Avisos.canais(this)
        val abre = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE
        )
        val aviso = NotificationCompat.Builder(this, Avisos.CANAL_VIGIA)
            .setSmallIcon(R.drawable.ic_aviso)
            .setContentTitle("Avisos das abas ligados")
            .setContentText("O Keep acompanha as abas dos computadores pareados.")
            // Its channel is born off (Avisos.canais): Android needs the notification for the service, not on show.
            .setContentIntent(abre)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .build()
        val tipo = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0
        ServiceCompat.startForeground(this, ID, aviso, tipo)
        Ronda.marca(this)
        // Ended by the system, it is not started again by itself: the watching it stands for ended with the process.
        return START_NOT_STICKY
    }

    /** The person took the app out of the recents: the notices end with it, until the app opens again. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        ligado = false
        stopSelf()
    }

    override fun onDestroy() {
        Ronda.desmarca(this)
        Acordado.solta()
        super.onDestroy()
    }

    companion object {
        private const val ID = 1

        /**
         * Whether the notices are on: as the page last asked (AparelhoPlugin.servico), until the app's task goes
         * (onTaskRemoved); the activity that ends takes the process with it (MainActivity.onDestroy). The watching
         * asks before every look, and ends when they are off. Not set by the service's own start and end,
         * which come later: a start right after a stop would see the old one's end after the new start, and the
         * watching would end with the notices on.
         */
        @Volatile
        var ligado = false
    }
}

/**
 * The CPU kept awake for the watching, for a while: as a line from a computer is read and its news posted, through a
 * round, or until the next look at a computer whose `keep` does not tell by itself (asked every 15 s, as before
 * 0.3.244). A call never shortens the time already asked for. With nothing asked, the phone sleeps.
 */
internal object Acordado {
    private var trava: PowerManager.WakeLock? = null
    private var ate = 0L

    @Synchronized
    fun por(contexto: Context, ms: Long) {
        if (ms <= 0) return
        val agora = SystemClock.elapsedRealtime()
        val t = trava ?: contexto.applicationContext.getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "keep:vigia")
            .apply { setReferenceCounted(false) }
            .also { trava = it }
        if (t.isHeld && ate >= agora + ms) return
        ate = agora + ms
        t.acquire(ms)
    }

    @Synchronized
    fun solta() {
        trava?.takeIf { it.isHeld }?.release()
        ate = 0
    }
}

/**
 * The watching's round while the notices are on: about every 10 min, in Doze too (an alarm allowed while idle, which
 * Android spaces out to 9 min or more there), the CPU awake for 30 s. The watching needs that to see a computer that
 * went quiet and to connect to it again: its timers do not count the time the phone sleeps, and a connection that died
 * with the network wakes nothing.
 */
internal object Ronda {
    private const val INTERVALO_MS = 10 * 60 * 1000L
    const val ACORDADO_MS = 30 * 1000L

    private fun intencao(contexto: Context): PendingIntent = PendingIntent.getBroadcast(
        contexto, 0, Intent(contexto, RondaReceptor::class.java),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    fun marca(contexto: Context) {
        contexto.getSystemService(AlarmManager::class.java).setAndAllowWhileIdle(
            AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + INTERVALO_MS, intencao(contexto),
        )
    }

    fun desmarca(contexto: Context) {
        contexto.getSystemService(AlarmManager::class.java).cancel(intencao(contexto))
    }
}

/** A round come due: the CPU awake for it, and the next one set, while the notices are on. */
class RondaReceptor : BroadcastReceiver() {
    override fun onReceive(contexto: Context, intent: Intent) {
        if (!VigiaServico.ligado) return
        Acordado.por(contexto, Ronda.ACORDADO_MS)
        Ronda.marca(contexto)
    }
}

/** The notifications' channels, and what a tapped one carries to open its tab. */
internal object Avisos {
    const val CANAL_ABAS = "abas"
    const val CANAL_VIGIA = "vigia-mudo"

    /** The action of the intent a tapped notification sends to MainActivity. */
    const val ABRE = "br.ttwwnn.keep.ABRE"

    fun canais(contexto: Context) {
        if (Build.VERSION.SDK_INT < 26) return
        val gerente = contexto.getSystemService(NotificationManager::class.java)
        gerente.createNotificationChannel(
            NotificationChannel(CANAL_ABAS, "Avisos das abas", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "Uma aba espera você, entregou o que você pediu ou pede o uso de uma senha."
            }
        )
        // Off from birth (pedido de 16/12/2026: "não quero mais receber essa notificação"); the service runs the same.
        // The old channel, MIN, which Android raised to LOW and showed, goes: an app cannot lower one it made.
        gerente.deleteNotificationChannel("vigia")
        gerente.createNotificationChannel(
            NotificationChannel(CANAL_VIGIA, "Aviso fixo (pode desligar)", NotificationManager.IMPORTANCE_NONE).apply {
                description = "O aviso fixo de que o Keep acompanha as abas: desligado, e o Keep segue acompanhando."
            }
        )
    }

    /**
     * A secret of this install, in its private preferences (never in a backup): the intents of its notifications
     * carry it, and an intent without it opens nothing. MainActivity is the launcher's, so any app can start it with
     * any extras.
     */
    fun senha(contexto: Context): String {
        val prefs = contexto.getSharedPreferences("avisos", Context.MODE_PRIVATE)
        prefs.getString("toque", null)?.let { return it }
        val nova = UUID.randomUUID().toString()
        prefs.edit().putString("toque", nova).apply()
        return nova
    }
}
