package br.ttwwnn.keep

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.provider.Settings

/**
 * Android's debugging, on while the app is open and off once it is closed, as Tailscale is (Tailscale.kt calls both;
 * docs/android.md, "A depuração do Android"). Only where the person gave the app, through adb, the permission it cannot
 * take by itself; without it, nothing is done. The developer options are turned on, and never off.
 */
internal object Depuracao {
    /** Android's own name for the wireless debugging, which its SDK does not publish. */
    private const val SEM_FIO = "adb_wifi_enabled"

    fun pode(contexto: Context) =
        contexto.checkSelfPermission(Manifest.permission.WRITE_SECURE_SETTINGS) == PackageManager.PERMISSION_GRANTED

    private fun poe(contexto: Context, nome: String, valor: Int) {
        if (Settings.Global.getInt(contexto.contentResolver, nome, 0) == valor) return
        runCatching { Settings.Global.putInt(contexto.contentResolver, nome, valor) }
    }

    fun liga(contexto: Context) {
        if (!pode(contexto)) return
        poe(contexto, Settings.Global.DEVELOPMENT_SETTINGS_ENABLED, 1)
        poe(contexto, Settings.Global.ADB_ENABLED, 1)
    }

    fun semFio(contexto: Context, ligada: Boolean) = poe(contexto, SEM_FIO, if (ligada) 1 else 0)

    /** The wireless one too: the app may close before its two minutes are over (ControleServico.depuracao). */
    fun desliga(contexto: Context) {
        if (!pode(contexto)) return
        semFio(contexto, false)
        poe(contexto, Settings.Global.ADB_ENABLED, 0)
    }
}
