package com.stitch.app.core

import org.json.JSONObject

/**
 * JNI bridge to the Rust engine (`libstitch_jni.so`).
 *
 * Control-plane JSON only — pixels never cross JNI.
 *
 * M0: [nativeProbe] is a hello-world that proves the .so is loaded and
 * callable. M1 adds the job API:
 *
 * ```kotlin
 * external fun nativeStartJob(kind: String, paramsJson: String): Long
 * external fun nativePollJob(id: Long): String   // {state, progress, result?, error?}
 * external fun nativeCancelJob(id: Long): Boolean
 * ```
 *
 * All boundary calls are wrapped in `catch_unwind` on the Rust side so a
 * panic becomes an error JSON, never a process crash (PRD §5).
 */
object NativeBridge {

    private const val LIB_NAME = "stitch_jni"
    @Volatile private var loaded = false

    init {
        loaded = tryLoad()
    }

    /**
     * M0: returns false so the UI can show "engine not ready".
     * M1: returns the real load status.
     */
    private fun tryLoad(): Boolean {
        return try {
            System.loadLibrary(LIB_NAME)
            true
        } catch (t: Throwable) {
            false
        }
    }

    /** True when the native library is available. */
    fun isLoaded(): Boolean = loaded

    /**
     * M0 probe: returns the engine's hello-world JSON.
     *
     * @param inputsJson JSON array of input file paths (M0: unused).
     * @return JSON object, e.g. `{"ok":true,"engine":"stitch","version":"0.1.0"}`.
     */
    @JvmStatic
    external fun nativeProbe(inputsJson: String): String

    /**
     * Parse the probe result into a small value object (M0 convenience).
     */
    fun probe(inputs: List<String>): ProbeResult {
        if (!loaded) return ProbeResult(notReady = true)
        val raw = nativeProbe(inputs.map { it }.toJSONArray())
        return try {
            val o = JSONObject(raw)
            ProbeResult(
                ok = o.optBoolean("ok", false),
                engine = o.optString("engine"),
                version = o.optString("version"),
                notReady = false
            )
        } catch (e: Exception) {
            ProbeResult(ok = false, error = e.message, notReady = false)
        }
    }

    // ------------------------------------------------------------------

    /** Result of a probe call. */
    data class ProbeResult(
        val ok: Boolean = false,
        val engine: String = "",
        val version: String = "",
        val notReady: Boolean = false,
        val error: String? = null,
    ) {
        val summary: String
            get() = if (notReady) "engine not loaded"
            else "engine=$engine v$version ok=$ok${error?.let { " err=$it" } ?: ""}"
    }

    private fun List<String>.toJSONArray(): String =
        "[${joinToString(",") { "\"$it\"" }}]"
}
