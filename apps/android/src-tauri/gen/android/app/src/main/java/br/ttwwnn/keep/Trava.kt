package br.ttwwnn.keep

import android.app.Activity
import android.graphics.drawable.GradientDrawable
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.os.SystemClock
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import androidx.annotation.RequiresApi
import androidx.core.content.ContextCompat

/**
 * The app opens only to the person (docs/android.md, "Segurança"): their fingerprint, or the phone's PIN, on opening it
 * and on coming back after a minute away. What is behind it is a terminal on their computers, and a stolen phone may be
 * unlocked. Until then a cover hides the page and takes every touch and key, also from the accessibility services; the
 * page runs under it, with its notices. A phone without a screen lock, or before Android 11, has none of this.
 *
 * The same question, asked anew each time, stands before a use of a kept password is allowed (`confirma`): the
 * computer's control touches this phone's screen, and the program that asked could touch "Permitir" by itself.
 */
internal object Trava {
    private const val FORA_MS = 60_000L

    private var aberta = false
    private var saiuEm = 0L
    private var capa: View? = null

    /** A question of Android's on the screen: one at a time. */
    private var perguntando = false

    /** Asked since the app came to the front: refused, it waits for the button, and does not ask again by itself. */
    private var perguntou = false

    /** What waits for the app to be open to be asked. */
    private val espera = ArrayDeque<() -> Unit>()

    val fechada get() = capa != null

    private fun vale(a: Activity) = Build.VERSION.SDK_INT >= 30 &&
        a.getSystemService(BiometricManager::class.java).canAuthenticate(BIOMETRIC_STRONG or DEVICE_CREDENTIAL) ==
        BiometricManager.BIOMETRIC_SUCCESS

    fun chegou(a: Activity) {
        if (aberta && SystemClock.elapsedRealtime() - saiuEm < FORA_MS) return
        aberta = false
        if (vale(a)) cobre(a) else abre(a)
    }

    fun naFrente(a: Activity) {
        if (fechada && !perguntou && Build.VERSION.SDK_INT >= 30) pede(a)
    }

    fun saiu() {
        saiuEm = SystemClock.elapsedRealtime()
        perguntou = false
    }

    @RequiresApi(30)
    private fun pede(a: Activity) {
        if (perguntando) return
        perguntou = true
        pergunta(a, "Abrir o Keep", null) { if (it) abre(a) }
    }

    private fun descobre() {
        capa?.let { (it.parent as? ViewGroup)?.removeView(it) }
        capa = null
    }

    private fun abre(a: Activity) {
        aberta = true
        descobre()
        a.findViewById<View>(android.R.id.content).importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        while (espera.isNotEmpty()) espera.removeFirst()()
    }

    /** The person's yes to what `titulo` and `texto` say, never taken from the opening of the app. On the UI's thread. */
    fun confirma(a: Activity, titulo: String, texto: String, feito: (Boolean) -> Unit) {
        if (!vale(a) || Build.VERSION.SDK_INT < 30) return feito(true)
        if (fechada) {
            espera.addLast { confirma(a, titulo, texto, feito) }
            return
        }
        if (perguntando) return feito(false)
        pergunta(a, titulo, texto, feito)
    }

    @RequiresApi(30)
    private fun pergunta(a: Activity, titulo: String, texto: String?, feito: (Boolean) -> Unit) {
        perguntando = true
        val fim = { sim: Boolean ->
            perguntando = false
            feito(sim)
        }
        BiometricPrompt.Builder(a)
            .setTitle(titulo)
            .apply { if (texto != null) setDescription(texto) }
            .setAllowedAuthenticators(BIOMETRIC_STRONG or DEVICE_CREDENTIAL)
            .build()
            .authenticate(CancellationSignal(), a.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(r: BiometricPrompt.AuthenticationResult) = fim(true)

                // Cancelled, or locked out: a finger not recognized is not the end, and Android asks again by itself.
                override fun onAuthenticationError(codigo: Int, erro: CharSequence) = fim(false)
            })
    }

    private fun cobre(a: Activity) {
        // Of an activity Android made again, the old one's cover covers nothing.
        if (capa?.context === a) return
        descobre()
        val dp = a.resources.displayMetrics.density
        val claro = ContextCompat.getColor(a, R.color.sobre_o_fundo)
        capa = LinearLayout(a).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            isClickable = true
            isFocusableInTouchMode = true
            setBackgroundColor(ContextCompat.getColor(a, R.color.fundo))
            addView(TextView(a).apply {
                text = "O Keep está bloqueado"
                textSize = 20f
                gravity = Gravity.CENTER
                setTextColor(claro)
            })
            addView(
                Button(a).apply {
                    text = "Desbloquear"
                    isAllCaps = false
                    textSize = 16f
                    setTextColor(claro)
                    background = GradientDrawable().apply {
                        cornerRadius = 12 * dp
                        setStroke(dp.toInt().coerceAtLeast(1), claro)
                    }
                    setPadding((24 * dp).toInt(), 0, (24 * dp).toInt(), 0)
                    setOnClickListener { if (Build.VERSION.SDK_INT >= 30) pede(a) }
                },
                LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, (48 * dp).toInt()).apply { topMargin = (24 * dp).toInt() },
            )
        }
        (a.window.decorView as ViewGroup).addView(capa, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        a.findViewById<View>(android.R.id.content).importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        // The focus out of the page: text put by an accessibility service goes to what has it.
        capa?.requestFocus()
        if (Build.VERSION.SDK_INT >= 30) a.window.insetsController?.hide(android.view.WindowInsets.Type.ime())
    }
}
