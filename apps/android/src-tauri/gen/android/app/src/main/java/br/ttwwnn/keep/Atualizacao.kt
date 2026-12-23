package br.ttwwnn.keep

import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.os.PowerManager
import android.util.Log
import androidx.annotation.RequiresApi
import androidx.core.app.NotificationCompat
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import org.json.JSONArray
import org.json.JSONObject

/**
 * The app's own update, from the project's Releases (docs/android.md, "O app se atualiza"). By the button of its first
 * screen, or by itself (Android 12 and later, which lets an app update itself without asking): looked for every 15 min,
 * and installed only with the screen off and nobody using the phone through the app, since the install ends it. The app
 * that was giving notices then opens again behind the lock screen. Android refuses an APK signed with another key.
 */
internal object Atualizacao {
    class Nova(val versao: String, val asset: JSONObject)

    private const val TRABALHO = 1
    private const val AVISO = 8
    private const val INTERVALO_MS = 15 * 60_000L
    /** The version tried by itself: once each. One Android wanted to ask about, or refused, is left to the button. */
    private const val TENTADA = "tentada"
    /** The notices were on when the install began. */
    private const val REABRE = "reabre"
    /** On the intent that opens the app again: straight to the back. */
    const val ATRAS = "br.ttwwnn.keep.ATRAS"

    private fun prefs(contexto: Context) = contexto.getSharedPreferences("atualizacao", Context.MODE_PRIVATE)

    fun atual(contexto: Context) = contexto.packageManager.getPackageInfo(contexto.packageName, 0).versionName ?: "0.0.0"

    fun baixados(contexto: Context) = File(contexto.cacheDir, "baixados")

    private fun abreNaWeb(url: String) = (URL(url).openConnection() as HttpURLConnection).apply {
        connectTimeout = 15_000
        readTimeout = 30_000
        setRequestProperty("User-Agent", "Keep-Android")
        if (responseCode != 200) throw IOException("o GitHub respondeu $responseCode")
    }

    fun numero(versao: String) = versao.split('.').fold(0L) { n, p -> n * 100_000 + p.toLong() }

    /** The newest APK published, null when it is this one. */
    fun procura(contexto: Context): Nova? {
        val lista = JSONArray(
            abreNaWeb("https://api.github.com/repos/ttwwnn/keep/releases?per_page=50").inputStream.bufferedReader().use { it.readText() },
        )
        val nome = Regex("""Keep-(\d+\.\d+\.\d+)\.apk""")
        return (0 until lista.length()).map { lista.getJSONObject(it) }
            .filter { it.getString("tag_name").startsWith("android-v") }
            .flatMap { r -> r.getJSONArray("assets").let { a -> (0 until a.length()).map(a::getJSONObject) } }
            .mapNotNull { a -> nome.matchEntire(a.getString("name"))?.let { Nova(it.groupValues[1], a) } }
            .maxByOrNull { numero(it.versao) }
            ?.takeIf { numero(it.versao) > numero(atual(contexto)) }
    }

    /** That APK here, checked against the SHA-256 GitHub gives for it. */
    fun baixa(contexto: Context, nova: Nova): File {
        val arquivo = File(baixados(contexto).apply { mkdirs() }, "Keep.apk")
        abreNaWeb(nova.asset.getString("browser_download_url")).inputStream.use { de ->
            arquivo.outputStream().use { copiaAte(de, it, 200L shl 20) }
        }
        val soma = MessageDigest.getInstance("SHA-256")
        arquivo.forEachBlock { bloco, n -> soma.update(bloco, 0, n) }
        if (nova.asset.optString("digest") != "sha256:" + soma.digest().joinToString("") { "%02x".format(it) }) {
            arquivo.delete()
            throw IOException("o arquivo chegou diferente do publicado")
        }
        return arquivo
    }

    fun agenda(contexto: Context) {
        if (Build.VERSION.SDK_INT < 31) return
        val agendador = contexto.getSystemService(JobScheduler::class.java)
        if (agendador.getPendingJob(TRABALHO) != null) return
        agendador.schedule(
            JobInfo.Builder(TRABALHO, ComponentName(contexto, AtualizacaoServico::class.java))
                .setPeriodic(INTERVALO_MS)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                .build(),
        )
    }

    private fun parado(contexto: Context) = !contexto.getSystemService(PowerManager::class.java).isInteractive &&
        !AssistenteServico.ativo && (Build.VERSION.SDK_INT < 30 || ControleServico.atual?.avisando != true)

    /** Looks, fetches and installs: this process ends in it when it works. Off the main thread. */
    @RequiresApi(31)
    fun sozinha(contexto: Context) {
        if (!parado(contexto) || !contexto.packageManager.canRequestPackageInstalls()) return
        val nova = procura(contexto) ?: return
        if (prefs(contexto).getString(TENTADA, null) == nova.versao) return
        val arquivo = baixa(contexto, nova)
        val instalador = contexto.packageManager.packageInstaller
        val id = instalador.createSession(
            PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                setAppPackageName(contexto.packageName)
                setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
            },
        )
        instalador.openSession(id).use { sessao ->
            sessao.openWrite("Keep.apk", 0, arquivo.length()).use { para ->
                arquivo.inputStream().use { it.copyTo(para) }
                sessao.fsync(para)
            }
            // The phone may have been picked up during the download: the next look installs it.
            if (!parado(contexto)) return sessao.abandon()
            prefs(contexto).edit().putString(TENTADA, nova.versao).putBoolean(REABRE, VigiaServico.ligado).commit()
            // Mutable: Android writes the outcome on it.
            sessao.commit(
                PendingIntent.getBroadcast(
                    contexto, 0, Intent(contexto, AtualizacaoReceptor::class.java),
                    PendingIntent.FLAG_MUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                ).intentSender,
            )
        }
    }

    private fun intencao(contexto: Context) =
        Intent(contexto, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra(ATRAS, true)

    /** Updated: the app opens again behind, if it was giving notices. Android lets it only with the control on
     *  (ControleServico); a notification stands for it until the app opens. */
    fun reabre(contexto: Context) {
        if (!prefs(contexto).getBoolean(REABRE, false)) return
        Avisos.canais(contexto)
        val toque = PendingIntent.getActivity(
            contexto, AVISO, Intent(contexto, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        runCatching {
            contexto.getSystemService(NotificationManager::class.java).notify(
                AVISO,
                NotificationCompat.Builder(contexto, Avisos.CANAL_ABAS)
                    .setSmallIcon(R.drawable.ic_aviso)
                    .setContentTitle("Keep atualizado")
                    .setContentText("Toque para voltar a receber os avisos das abas.")
                    .setContentIntent(toque)
                    .setAutoCancel(true)
                    .setSilent(true)
                    .build(),
            )
        }
        runCatching { contexto.startActivity(intencao(contexto)) }
    }

    fun abriu(contexto: Context) {
        agenda(contexto)
        if (!prefs(contexto).getBoolean(REABRE, false)) return
        prefs(contexto).edit().remove(REABRE).apply()
        contexto.getSystemService(NotificationManager::class.java).cancel(AVISO)
    }
}

@RequiresApi(31)
class AtualizacaoServico : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        Thread {
            runCatching { Atualizacao.sozinha(applicationContext) }.onFailure { Log.w("keep", "atualização: $it") }
            jobFinished(params, false)
        }.start()
        return true
    }

    override fun onStopJob(params: JobParameters) = false
}

/** The app was updated (Android's word), or its own install did not go through. */
class AtualizacaoReceptor : BroadcastReceiver() {
    override fun onReceive(contexto: Context, intent: Intent) {
        if (intent.action == Intent.ACTION_MY_PACKAGE_REPLACED) {
            Atualizacao.agenda(contexto)
            Atualizacao.reabre(contexto)
        } else {
            Log.w("keep", "atualização: ${intent.getIntExtra(PackageInstaller.EXTRA_STATUS, 0)} ${intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)}")
        }
    }
}
