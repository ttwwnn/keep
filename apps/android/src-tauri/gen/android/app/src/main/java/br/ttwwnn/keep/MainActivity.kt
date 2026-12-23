package br.ttwwnn.keep

import android.content.res.Configuration
import android.graphics.drawable.ColorDrawable
import android.os.Bundle
import android.os.Process
import android.view.KeyEvent
import android.view.View
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // Back on the first screen sends the app behind, as Android 12 and later do by themselves: on older ones it would
    // end the activity, and the process with it (onDestroy). Registered before the page's own back
    // (Tauri's AppPlugin, with the WebView's history, added when the page loads), it runs only when that one has
    // nothing to go back to.
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        moveTaskToBack(true)
      }
    })
    Atualizacao.abriu(this)
    if (intent.getBooleanExtra(Atualizacao.ATRAS, false)) moveTaskToBack(true)
    segueOTema()
    // The page never under the bars nor under the keyboard, on every Android: the terminal shrinks to what shows,
    // its last line just above the keyboard.
    val conteudo = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(conteudo) { vista, insets ->
      val margem = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      )
      vista.setPadding(margem.left, margem.top, margem.right, margem.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  override fun onStart() {
    super.onStart()
    Trava.chegou(this)
    Tailscale.abriu(this)
  }

  override fun onResume() {
    super.onResume()
    Trava.naFrente(this)
  }

  override fun onStop() {
    Trava.saiu()
    super.onStop()
  }

  // The page keeps the focus under the lock's cover: a hardware keyboard's keys stop here, but for the back's.
  override fun dispatchKeyEvent(event: KeyEvent): Boolean =
    if (!Trava.fechada) super.dispatchKeyEvent(event)
    else {
      if (event.keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) moveTaskToBack(true)
      true
    }

  // The activity that ends (out of the recents, or ended by Android) takes the process with it, before its native
  // teardown: Tauri does not make an activity again in the same process (the page opened next would not reach Rust: no
  // computers, no notices), and that teardown races itself (a mutex locked after it was destroyed brings the process
  // down). The next opening starts from scratch, and the notices, still on, come back with it; the service and its
  // notification end with the process. No change of configuration makes it again (all are in the manifest's
  // configChanges); one Android adds later would, and ends the process too.
  override fun onDestroy() {
    // Not when Android ended it to take its memory: the app is still in the recents.
    if (isFinishing) Tailscale.fechou(this)
    Process.killProcess(Process.myPid())
    super.onDestroy()
  }

  // The phone went light or dark with the app open: the activity takes uiMode changes itself and is not made again
  // (which would close the tab on the screen), so what is the window's follows here; the page follows by itself.
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    segueOTema()
  }

  /** Behind the bars, the page's own ground (colors.xml; values-night for the dark one), and their icons dark on the
   *  light one, light on the dark. */
  private fun segueOTema() {
    window.setBackgroundDrawable(ColorDrawable(ContextCompat.getColor(this, R.color.fundo)))
    val claro = (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) != Configuration.UI_MODE_NIGHT_YES
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = claro
      isAppearanceLightNavigationBars = claro
    }
  }

  // The first key of a hardware keyboard takes Android out of touch mode, and the WebView, given the focus then,
  // would hand the page's to its first button: the back arrow, which the next space or Enter presses. The focus
  // stays where the page put it (the terminal).
  override fun onWebViewCreate(webView: WebView) {
    webView.settings.setNeedInitialFocus(false)
    // The computer's screen, wider than the phone, is drawn whole in letters as small as that takes (terminal.tsx):
    // the WebView would draw none under 8, over the next ones.
    webView.settings.minimumFontSize = 1
    webView.settings.minimumLogicalFontSize = 1
  }
}
