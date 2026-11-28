package com.stitch.app.core

import org.json.JSONArray
import org.json.JSONObject

/**
 * JNI bridge to the Rust engine (`libstitch_jni.so`).
 *
 * Control-plane JSON only — pixels never cross JNI. Every native call is
 * wrapped in `catch_unwind` on the Rust side, so a panic becomes an error
 * JSON instead of crashing the process (PRD §5).
 */
object NativeBridge {

    private const val LIB_NAME = "stitch_jni"
    @Volatile private var loaded = false

    init {
        loaded = try {
            System.loadLibrary(LIB_NAME)
            true
        } catch (t: Throwable) {
            false
        }
    }

    /** True when the native library is available. */
    fun isLoaded(): Boolean = loaded

    // ---- Synchronous ----------------------------------------------------

    @JvmStatic
    external fun nativeProbe(inputsJson: String): String

    /** Probe image headers without decoding pixels. */
    fun probe(inputs: List<String>): ProbeResult {
        if (!loaded) return ProbeResult(notReady = true)
        val raw = safeCall { nativeProbe(JSONArray(inputs).toString()) }
            ?: return ProbeResult(ok = false, error = "native probe failed")
        return try {
            val o = JSONObject(raw)
            ProbeResult(
                ok = o.optBoolean("ok", false),
                engine = o.optString("engine"),
                version = o.optString("version"),
                infos = JSONArray(o.optString("infos", "[]")).let { arr ->
                    (0 until arr.length()).mapNotNull { i ->
                        val e = arr.optJSONObject(i) ?: return@mapNotNull null
                        ProbeInfo(
                            path = e.optString("path"),
                            width = e.optInt("width"),
                            height = e.optInt("height"),
                            format = e.optString("format"),
                            ok = e.optBoolean("ok"),
                        )
                    }
                },
            )
        } catch (e: Exception) {
            ProbeResult(ok = false, error = e.message, notReady = false)
        }
    }

    // ---- Background jobs (FR-11) ----------------------------------------

    @JvmStatic
    external fun nativeStartJob(kind: String, paramsJson: String): Long

    @JvmStatic
    external fun nativePollJob(id: Long): String

    @JvmStatic
    external fun nativeCancelJob(id: Long): Boolean

    /** Start a job; returns 0 when the kind is unknown or native is absent. */
    fun startJob(kind: JobKind, params: JSONObject): Long {
        if (!loaded) return 0
        return safeCall { nativeStartJob(kind.wire, params.toString()) }?.toLongOrNull() ?: 0
    }

    fun pollJob(id: Long): JobStatus {
        if (!loaded || id <= 0) return JobStatus(state = "error", error = "engine not loaded")
        val raw = safeCall { nativePollJob(id) }
            ?: return JobStatus(state = "error", error = "native poll failed")
        return try {
            val o = JSONObject(raw)
            JobStatus(
                state = o.optString("state", "error"),
                progress = o.optDouble("progress", 0.0).toFloat().coerceIn(0f, 1f),
                result = o.optString("result").takeIf { it.isNotEmpty() && it != "null" },
                error = o.optString("error").takeIf { it.isNotEmpty() && it != "null" },
            )
        } catch (e: Exception) {
            JobStatus(state = "error", error = e.message)
        }
    }

    fun cancelJob(id: Long): Boolean =
        loaded && id > 0 && (safeCall { nativeCancelJob(id) } ?: false)

    private inline fun <T> safeCall(block: () -> T): T? =
        try { block() } catch (t: Throwable) { null }

    // ---- Value objects --------------------------------------------------

    enum class JobKind(val wire: String) {
        STITCH("stitch"),
        ANALYZE("analyze"),
        UNZIP("unzip"),
    }

    data class ProbeInfo(
        val path: String,
        val width: Int,
        val height: Int,
        val format: String,
        val ok: Boolean,
    )

    data class ProbeResult(
        val ok: Boolean = false,
        val engine: String = "",
        val version: String = "",
        val infos: List<ProbeInfo> = emptyList(),
        val notReady: Boolean = false,
        val error: String? = null,
    ) {
        val summary: String
            get() = if (notReady) "engine not loaded"
            else "engine=$engine v$version ok=$ok${error?.let { " err=$it" } ?: ""}"
    }

    data class JobStatus(
        val state: String,
        val progress: Float = 0f,
        val result: String? = null,
        val error: String? = null,
    ) {
        val isTerminal: Boolean get() = state in setOf("done", "error", "cancelled")
    }
}
