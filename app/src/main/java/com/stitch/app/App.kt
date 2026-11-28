package com.stitch.app

import android.app.Application
import com.stitch.app.data.CrashLogger
import com.stitch.app.data.Session

/**
 * Application entry point.
 *
 * M0: minimal bootstrap. M2+ adds:
 *  - SAF tree-permission persistence (persistable URI permissions)
 *  - Export jobs run as coroutines (no foreground service)
 *  - DataStore settings restore (FR-13)
 */
class App : Application() {

    override fun onCreate() {
        super.onCreate()
        CrashLogger.install(this)
        Session.load(this)
        if (Session.lastCrash.value != null) {
            Session.message.value = "Error terakhir tersimpan di Pengaturan"
        }
        // Pre-create cache sub-dirs used by the Rust engine.
        val inputs = cacheDir.resolve("inputs")
        val out = cacheDir.resolve("out")
        if (!inputs.exists()) inputs.mkdirs()
        if (!out.exists()) out.mkdirs()
    }
}
