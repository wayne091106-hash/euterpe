package app.euterpe.player

import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Bitmap
import android.media.AudioManager
import android.os.Build
import android.os.Bundle
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.Lifecycle

class MainActivity : TauriActivity() {
  // The interface keeps its own history, so it decides what "back" means.
  override val handleBackNavigation = false
  private var web: WebView? = null
  internal val asking = Google.Asking(this)
  /** The page's process ended while nobody was looking. The page is built again on the way back. */
  private var lost = false

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // The volume keys mean the music, also while nothing plays.
    volumeControlStream = AudioManager.STREAM_MUSIC
    Playback.begin(this)
    Google.window = this
    Native.ready()
    if (savedInstanceState == null) Files.hand(this, intent)
  }

  /** A sound file opened from another app. */
  override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); Files.hand(this, intent) }

  override fun onStart() { super.onStart(); if (lost) { lost = false; recreate() }; Native.act("back", 0) }


  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    web?.settings?.textZoom = (newConfig.fontScale * 100).toInt()
  }

  override fun onDestroy() { if (Google.window === this) Google.window = null; super.onDestroy() }

  override fun onStop() { super.onStop(); if (!isChangingConfigurations) Native.act("away", 0) }

  override fun onWebViewCreate(webView: WebView) {
    val shell = Shell()
    web = webView
    // Until the page has been drawn the window shows the dark ground, not white.
    webView.setBackgroundColor(0xFF1A1D20.toInt())
    shell.turn(false)
    webView.post { webView.webViewClient = Guard(webView.webViewClient) }
    webView.addJavascriptInterface(shell, "Shell")
    ViewCompat.setOnApplyWindowInsetsListener(webView) { _, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      val density = resources.displayMetrics.density
      shell.edges = listOf(bars.top, bars.right, bars.bottom, bars.left).joinToString(" ") { (it / density).toString() }
      webView.evaluateJavascript("window.__edges && window.__edges()", null)
      insets
    }
    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        webView.evaluateJavascript("window.__back ? window.__back() : false") { done -> if (done != "true") moveTaskToBack(true) }
      }
    })
  }

  /** The page runs in a process of its own. When the system takes that away, the music goes on and only the page starts again. */
  inner class Guard(private val c: WebViewClient) : WebViewClient() {
    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest) = c.shouldInterceptRequest(view, request)
    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = c.shouldOverrideUrlLoading(view, request)
    override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) = c.onPageStarted(view, url, favicon)
    override fun onPageFinished(view: WebView, url: String) = c.onPageFinished(view, url)
    override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) = c.doUpdateVisitedHistory(view, url, isReload)
    override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) = c.onReceivedError(view, request, error)
    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
      web = null
      (view.parent as? ViewGroup)?.removeView(view)
      view.destroy()
      if (lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) recreate() else lost = true
      return true
    }
  }

  /** What the interface may ask of the shell. Nothing here reveals or changes anything outside the window. */
  inner class Shell {
    @Volatile var edges = "0 0 0 0"
      @JavascriptInterface get

    /** A phone turns only with the open player. The pages are made for reading upright. */
    @JavascriptInterface
    fun turn(on: Boolean) = runOnUiThread {
      requestedOrientation = if (on || resources.configuration.smallestScreenWidthDp >= 600) ActivityInfo.SCREEN_ORIENTATION_FULL_USER else ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
    }

    /** Friends in the same network reach the shared queue only with this permission. */
    @JavascriptInterface
    fun lan() = runOnUiThread {
      val wanted = "android.permission.ACCESS_LOCAL_NETWORK"
      if (Build.VERSION.SDK_INT >= 37 && checkSelfPermission(wanted) != PackageManager.PERMISSION_GRANTED) requestPermissions(arrayOf(wanted), 37)
    }

    /** Music files on this device can be read only with this permission. The answer goes to the player. */
    @JavascriptInterface
    fun sounds() = runOnUiThread { if (Files.allowed(this@MainActivity)) Native.act("sounds", 1) else this@MainActivity.requestPermissions(arrayOf(Files.RIGHT)) { Native.act("sounds", if (it == true) 1 else 0) } }

    /** What the person may change about this app in the system. */
    @JavascriptInterface
    fun rights() = runOnUiThread { startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS, android.net.Uri.fromParts("package", packageName, null))) }

    @JavascriptInterface
    fun dark(on: Boolean) = runOnUiThread {
      WindowCompat.getInsetsController(window, window.decorView).apply { isAppearanceLightStatusBars = !on; isAppearanceLightNavigationBars = !on }
    }
  }
}
