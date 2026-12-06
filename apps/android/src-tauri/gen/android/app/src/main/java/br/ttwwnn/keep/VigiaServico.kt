package br.ttwwnn.keep

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import java.util.UUID

/**
 * Keeps the app's process, and the watching in it (src-tauri/src/lib.rs, `vigia`), alive while the app is out of
 * sight, for the notifications of what happens in the tabs. A notification of its own says so for as long as it
 * runs, and a partial wake lock keeps the CPU awake for it: with the screen off, the phone would otherwise stop asking
 * the computers until something woke it. It does nothing else.
 */
class VigiaServico : Service() {
    private var acordado: PowerManager.WakeLock? = null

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
            .setContentIntent(abre)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .build()
        val tipo = if (Build.VERSION.SDK_INT >= 34) ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE else 0
        ServiceCompat.startForeground(this, ID, aviso, tipo)
        if (acordado == null) {
            acordado = getSystemService(PowerManager::class.java)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "keep:vigia")
                .apply { setReferenceCounted(false); acquire() }
        }
        // Ended by the system, it is not started again by itself: the watching it stands for ended with the process.
        return START_NOT_STICKY
    }

    /** The person took the app out of the recents: the notices end with it, until the app opens again. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        ligado = false
        stopSelf()
    }

    override fun onDestroy() {
        acordado?.release()
        acordado = null
        super.onDestroy()
    }

    companion object {
        private const val ID = 1

        /**
         * Whether the notices are on: as the page last asked (AparelhoPlugin.servico), until the app's task goes
         * (onTaskRemoved; leaving by back, which on Android 11 and older finishes the activity, keeps them). The
         * watching asks before every look, and ends when they are off. Not set by the service's own start and end,
         * which come later: a start right after a stop would see the old one's end after the new start, and the
         * watching would end with the notices on.
         */
        @Volatile
        var ligado = false
    }
}

/** The notifications' channels, and what a tapped one carries to open its tab. */
internal object Avisos {
    const val CANAL_ABAS = "abas"
    const val CANAL_VIGIA = "vigia"

    /** The action of the intent a tapped notification sends to MainActivity. */
    const val ABRE = "br.ttwwnn.keep.ABRE"

    fun canais(contexto: Context) {
        if (Build.VERSION.SDK_INT < 26) return
        val gerente = contexto.getSystemService(NotificationManager::class.java)
        gerente.createNotificationChannel(
            NotificationChannel(CANAL_ABAS, "Avisos das abas", NotificationManager.IMPORTANCE_HIGH).apply {
                description = "Uma aba espera você, terminou o turno, terminou um comando longo ou disse que concluiu."
            }
        )
        gerente.createNotificationChannel(
            NotificationChannel(CANAL_VIGIA, "Avisos ligados", NotificationManager.IMPORTANCE_MIN).apply {
                description = "O aviso fixo de que o Keep acompanha as abas."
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
