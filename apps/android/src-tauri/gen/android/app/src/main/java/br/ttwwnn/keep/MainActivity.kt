package br.ttwwnn.keep

import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // The page never under the bars nor under the keyboard, on every Android: the terminal shrinks to what shows,
    // its last line just above the keyboard. Behind the bars, the window's ground (themes.xml), the page's own.
    WindowCompat.getInsetsController(window, window.decorView).apply {
      isAppearanceLightStatusBars = false
      isAppearanceLightNavigationBars = false
    }
    val conteudo = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(conteudo) { vista, insets ->
      val margem = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      )
      vista.setPadding(margem.left, margem.top, margem.right, margem.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  // The first key of a hardware keyboard takes Android out of touch mode, and the WebView, given the focus then,
  // would hand the page's to its first button: the back arrow, which the next space or Enter presses. The focus
  // stays where the page put it (the terminal).
  override fun onWebViewCreate(webView: WebView) {
    webView.settings.setNeedInitialFocus(false)
  }
}
