package com.misterdownloadmanager.android

import android.app.Application
import android.os.Build
import android.webkit.WebView

/**
 * MDM has two processes: the app's (its screen, the engine, the downloads) and its browser's
 * (`:browser` in the manifest: [BrowserActivity] and every WebView). A graphics driver that stops
 * inside a page then holds the browser's process only (#2736). They talk through [AppLine] and
 * [BrowserLine].
 *
 * WebView's folder (sign-ins, cookies) is one process's at a time, and keeps its usual name, so
 * nobody is signed out. The app's process gives WebView up for good here: a use of it there by
 * mistake throws at once, instead of taking the browser's folder.
 */
class MdmApp : Application() {
    override fun onCreate() {
        super.onCreate()
        if (Build.VERSION.SDK_INT >= 28 && Application.getProcessName() == packageName) WebView.disableWebView()
    }
}
