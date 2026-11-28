package com.stitch.app.data

import android.content.Context
import java.io.File

/** Stores the last fatal/handled error so users can read it without logcat. */
object CrashLogger {
    private const val FILE_NAME = "last-error.txt"

    fun install(context: Context) {
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, error ->
            save(context, format("uncaught", error))
            previous?.uncaughtException(thread, error)
        }
    }

    fun load(context: Context): String? = try {
        File(context.filesDir, FILE_NAME).readText().takeIf { it.isNotBlank() }
    } catch (_: Throwable) {
        null
    }

    fun save(context: Context, text: String) {
        try {
            File(context.filesDir, FILE_NAME).writeText(text.take(12000))
        } catch (_: Throwable) {
            // Storage may be unavailable; never crash while logging.
        }
    }

    fun clear(context: Context) {
        try {
            File(context.filesDir, FILE_NAME).delete()
        } catch (_: Throwable) {
        }
    }

    fun format(tag: String, error: Throwable): String = buildString {
        append("$tag: ${error::class.java.name}: ${error.message}\n")
        error.stackTrace.take(20).forEach { append("  at $it\n") }
        var cause = error.cause
        var depth = 0
        while (cause != null && depth < 3) {
            append("caused by: ${cause::class.java.name}: ${cause.message}\n")
            cause = cause.cause
            depth++
        }
    }
}
