package br.ttwwnn.keep

import android.Manifest
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.provider.Settings
import androidx.core.content.ContextCompat

/**
 * Android's debugging, on while the control by a computer is (ControleServico; docs/android.md, "A depuração do
 * Android"), and off at once when the phone is plugged into a computer: a stolen phone is not opened by its cable. Only
 * where the person gave the app, through adb, the permission it cannot take by itself; without it, nothing is done. The
 * developer options are turned on, and never off.
 */
internal object Depuracao : BroadcastReceiver() {
    /** Told by Android, and kept (sticky): `connected` only with a computer at the other end, never with a charger. */
    private const val CABO = "android.hardware.usb.action.USB_STATE"

    /** Plugged into a computer now. */
    @Volatile
    var cabo = false
        private set

    fun vigia(contexto: Context) {
        ContextCompat.registerReceiver(contexto, this, IntentFilter(CABO), ContextCompat.RECEIVER_NOT_EXPORTED)
            ?.let { onReceive(contexto, it) }
    }

    override fun onReceive(contexto: Context, intent: Intent) {
        cabo = intent.getBooleanExtra("connected", false)
        if (cabo) desliga(contexto)
    }

    /** Android's own name for the wireless debugging, which its SDK does not publish. */
    private const val SEM_FIO = "adb_wifi_enabled"

    fun pode(contexto: Context) =
        contexto.checkSelfPermission(Manifest.permission.WRITE_SECURE_SETTINGS) == PackageManager.PERMISSION_GRANTED

    private fun poe(contexto: Context, nome: String, valor: Int) {
        if (Settings.Global.getInt(contexto.contentResolver, nome, 0) == valor) return
        runCatching { Settings.Global.putInt(contexto.contentResolver, nome, valor) }
    }

    fun liga(contexto: Context) {
        if (!pode(contexto) || cabo || ControleServico.atual == null) return
        poe(contexto, Settings.Global.DEVELOPMENT_SETTINGS_ENABLED, 1)
        poe(contexto, Settings.Global.ADB_ENABLED, 1)
    }

    fun semFio(contexto: Context, ligada: Boolean) = poe(contexto, SEM_FIO, if (ligada) 1 else 0)

    fun desliga(contexto: Context) {
        if (!pode(contexto)) return
        semFio(contexto, false)
        poe(contexto, Settings.Global.ADB_ENABLED, 0)
    }
}
