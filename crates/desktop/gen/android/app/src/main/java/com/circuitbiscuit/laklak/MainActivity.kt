package com.circuitbiscuit.laklak

import android.app.PictureInPictureParams
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import android.util.Rational
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  /** A watched stream is focused (set by the app through AppInfo.setWatching). */
  @Volatile var watching = false
  private var web: WebView? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  // Runs before the first page load, so `window.LaklakAndroid` is there from the start.
  override fun onWebViewCreate(webView: WebView) {
    web = webView
    webView.addJavascriptInterface(AppInfo(this), "LaklakAndroid")
  }

  // Home or app switch while watching: the system's small window takes over (API 26+).
  override fun onUserLeaveHint() {
    super.onUserLeaveHint()
    if (watching && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      // Devices without PiP (some TVs, low-RAM) throw here.
      try {
        enterPictureInPictureMode(PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).build())
      } catch (e: Exception) {}
    }
  }

  override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
    super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
    web?.evaluateJavascript("document.documentElement.classList.toggle('pip', $isInPictureInPictureMode)", null)
  }
}

/** What the app (glue.js `androidInstaller`) may ask the Android side. Kept by proguard-rules.pro. */
class AppInfo(private val activity: MainActivity) {
  /** The app tells us whether a watched stream is focused; only then does leaving the app open the small window. */
  @JavascriptInterface
  fun setWatching(on: Boolean) {
    activity.watching = on
  }

  /** The store that installed Laklak: "com.android.vending" for Google Play, "" for a sideloaded APK. */
  @JavascriptInterface
  fun installer(): String = try {
    val pm = activity.packageManager
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      pm.getInstallSourceInfo(activity.packageName).installingPackageName
    } else {
      @Suppress("DEPRECATION")
      pm.getInstallerPackageName(activity.packageName)
    } ?: ""
  } catch (e: Exception) {
    ""
  }
}
