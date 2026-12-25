package com.eroid.vpn.ui

import android.annotation.SuppressLint
import android.net.Uri
import android.view.View
import android.webkit.*
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewFeature
import com.eroid.vpn.model.normalizeSite
import com.eroid.vpn.ui.theme.LocalThemeColors

// The override applies only to WebViews in this process. Never navigate before
// the completion callback or fall back to the device network on proxy failure.
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun SiteWindow(host: String, port: Int, close: () -> Unit) {
    val context = LocalContext.current
    val colors = LocalThemeColors.current
    val executor = remember(context) { ContextCompat.getMainExecutor(context) }
    var error by remember { mutableStateOf<String?>(null) }
    var ready by remember(port) { mutableStateOf(false) }
    var address by remember { mutableStateOf(host) }
    var loading by remember { mutableStateOf(true) }
    var browser by remember { mutableStateOf<WebView?>(null) }
    var fullscreen by remember { mutableStateOf<View?>(null) }
    var fullscreenCallback by remember { mutableStateOf<WebChromeClient.CustomViewCallback?>(null) }
    fun exitFullscreen() {
        fullscreen = null
        fullscreenCallback?.onCustomViewHidden()
        fullscreenCallback = null
    }
    fun back() {
        val instance = browser
        when {
            fullscreen != null -> exitFullscreen()
            instance != null && instance.canGoBack() -> instance.goBack()
            else -> close()
        }
    }
    BackHandler { back() }
    DisposableEffect(port) {
        var active = true
        runCatching {
            if (!WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)) {
                error = "Обновите Android System WebView для открытия сайтов через VPN."
                return@runCatching
            }
            val config = ProxyConfig.Builder().addProxyRule("http://127.0.0.1:$port").build()
            ProxyController.getInstance().setProxyOverride(config, executor) { if (active) ready = true }
        }.onFailure { error = "Обновите Android System WebView для открытия сайтов через VPN." }
        onDispose {
            active = false
            exitFullscreen()
            browser?.stopLoading()
            browser?.destroy()
            browser = null
            // Leave the last proxy in place until the next session replaces it.
            // A background request must not fall through to a direct connection.
        }
    }
    Box(Modifier.fillMaxSize().background(colors.background).safeDrawingPadding().imePadding()) {
        Column(Modifier.fillMaxSize()) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                IconButton({ back() }) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Назад") }
                Column(Modifier.weight(1f)) {
                    Text("Через VPN", color = colors.primary, fontSize = 12.sp)
                    Text(address, maxLines = 1, overflow = TextOverflow.Ellipsis, fontSize = 14.sp)
                }
                IconButton({ browser?.reload() }) { Icon(Icons.Outlined.Refresh, "Обновить") }
                IconButton(close) { Icon(Icons.Outlined.Close, "Закрыть") }
            }
            if (loading && error == null) LinearProgressIndicator(Modifier.fillMaxWidth())
            error?.let { Text(it, Modifier.padding(16.dp), color = colors.pingBad) }
            if (ready) AndroidView(modifier = Modifier.fillMaxSize(), factory = { ctx ->
                WebView(ctx).apply {
                    browser = this
                    settings.javaScriptEnabled = true
                    settings.domStorageEnabled = true
                    settings.allowFileAccess = false
                    settings.allowContentAccess = false
                    settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                    webViewClient = object : WebViewClient() {
                        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
                            request.url.scheme !in listOf("https", "http")
                        override fun onPageStarted(view: WebView, url: String, favicon: android.graphics.Bitmap?) {
                            address = Uri.parse(url).host ?: host
                            loading = true
                        }
                        override fun onPageFinished(view: WebView, url: String) {
                            loading = false
                        }
                    }
                    webChromeClient = object : WebChromeClient() {
                        override fun onShowCustomView(view: View, callback: CustomViewCallback) {
                            fullscreenCallback = callback
                            fullscreen = view
                        }
                        override fun onHideCustomView() = exitFullscreen()
                    }
                    normalizeSite(host)?.let { loadUrl("https://$it/") }
                }
            })
        }
        fullscreen?.let { view ->
            AndroidView(factory = { view }, modifier = Modifier.fillMaxSize().background(androidx.compose.ui.graphics.Color.Black))
        }
    }
}
