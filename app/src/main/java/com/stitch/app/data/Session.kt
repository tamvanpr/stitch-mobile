package com.stitch.app.data

import android.content.Context
import androidx.compose.runtime.mutableStateOf
import com.stitch.app.core.NativeBridge
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Settings persisted across launches (FR-13). */
data class Settings(
    val theme: String = "light",
    val language: String = "id",
    val maxSliceH: Int = 10_000,
    val gap: Int = 0,
    val background: String = "#FFFFFF",
    val quality: Int = 90,
    val format: String = "jpeg",
    val outputMode: String = "slices",
    val sensitivity: String = "low",
    val sizeCapMb: Int = 0,
)

object SettingsStore {
    private const val PREFS = "stitch_settings"
    private val KEY = Settings()

    fun load(ctx: Context): Settings {
        val p = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        return Settings(
            theme = p.getString("theme", KEY.theme) ?: KEY.theme,
            language = p.getString("language", KEY.language) ?: KEY.language,
            maxSliceH = p.getInt("maxSliceH", KEY.maxSliceH),
            gap = p.getInt("gap", KEY.gap),
            background = p.getString("background", KEY.background) ?: KEY.background,
            quality = p.getInt("quality", KEY.quality),
            format = p.getString("format", KEY.format) ?: KEY.format,
            outputMode = p.getString("outputMode", KEY.outputMode) ?: KEY.outputMode,
            sensitivity = p.getString("sensitivity", KEY.sensitivity) ?: KEY.sensitivity,
            sizeCapMb = p.getInt("sizeCapMb", KEY.sizeCapMb),
        )
    }

    fun save(ctx: Context, s: Settings) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().apply {
            putString("theme", s.theme)
            putString("language", s.language)
            putInt("maxSliceH", s.maxSliceH)
            putInt("gap", s.gap)
            putString("background", s.background)
            putInt("quality", s.quality)
            putString("format", s.format)
            putString("outputMode", s.outputMode)
            putString("sensitivity", s.sensitivity)
            putInt("sizeCapMb", s.sizeCapMb)
            apply()
        }
    }
}

/**
 * Single source of truth shared by the Compose screens. Compose state is
 * held in `MutableState` fields so screens simply read `.value`.
 */
object Session {
    val inputs = mutableStateOf<List<String>>(emptyList())
    val settings = mutableStateOf(Settings())
    val jobId = mutableStateOf(0L)
    val jobStatus = mutableStateOf(NativeBridge.JobStatus("idle"))
    val message = mutableStateOf("")
    val lastCrash = mutableStateOf<String?>(null)
    val resultFiles = mutableStateOf<List<String>>(emptyList())
    val stripPath = mutableStateOf("")
    val cuts = mutableStateOf<List<Int>>(emptyList())
    val cutRisks = mutableStateOf<List<Boolean>>(emptyList())
    val lockedCuts = mutableStateOf<Set<Int>>(emptySet())

    fun load(ctx: Context) {
        settings.value = SettingsStore.load(ctx)
        lastCrash.value = CrashLogger.load(ctx)
    }

    fun logError(ctx: Context, tag: String, error: Throwable) {
        val text = CrashLogger.format(tag, error)
        CrashLogger.save(ctx, text)
        lastCrash.value = text
    }

    fun updateSettings(ctx: Context, block: (Settings) -> Settings) {
        settings.value = block(settings.value)
        SettingsStore.save(ctx, settings.value)
    }

    fun setInputs(paths: List<String>) {
        inputs.value = paths
    }

    /** Generic move used by drag-and-drop (FR-04). */
    fun move(from: Int, to: Int) {
        val list = inputs.value.toMutableList()
        if (from !in list.indices || to !in list.indices) return
        list.add(to, list.removeAt(from))
        inputs.value = list
    }

    fun moveUp(i: Int) {
        val list = inputs.value.toMutableList()
        if (i <= 0 || i >= list.size) return
        java.util.Collections.swap(list, i, i - 1)
        inputs.value = list
    }

    fun moveDown(i: Int) {
        val list = inputs.value.toMutableList()
        if (i < 0 || i >= list.size - 1) return
        java.util.Collections.swap(list, i, i + 1)
        inputs.value = list
    }

    fun remove(i: Int) {
        val list = inputs.value.toMutableList()
        if (i in list.indices) {
            list.removeAt(i)
            inputs.value = list
        }
    }

    fun reverse() {
        inputs.value = inputs.value.asReversed()
    }

    /** Natural sort by file name: img2 < img10 (FR-04). */
    fun naturalSort() {
        inputs.value = inputs.value.sortedWith(compareBy<String> { naturalKey(it) }.thenBy { it })
    }

    internal fun naturalKey(path: String): String =
        File(path).nameWithoutExtension
            .lowercase()
            .replace(Regex("(\\d+)")) { m -> m.value.padStart(12, '0') }

    /** Move one cut, respecting FR-09: each slice is at most maxSliceH. */
    fun adjustCut(index: Int, newY: Int): Boolean {
        val list = cuts.value.toMutableList()
        if (index !in list.indices || index in lockedCuts.value) return false
        val prev = if (index == 0) 0 else list[index - 1]
        val next = if (index == list.lastIndex) Int.MAX_VALUE else list[index + 1]
        val upper = minOf(next - 1, prev + settings.value.maxSliceH)
        if (upper <= prev) return false
        list[index] = newY.coerceIn(prev + 1, upper)
        cuts.value = list
        return true
    }

    fun toggleLock(index: Int) {
        val set = lockedCuts.value.toMutableSet()
        if (!set.add(index)) set.remove(index)
        lockedCuts.value = set
    }

    /** Build the JSON plan consumed by the Rust `stitch` job. */
    fun planJson(): JSONObject {
        val s = settings.value
        val arr = JSONArray()
        inputs.value.forEachIndexed { i, path ->
            arr.put(JSONObject().put("path", path).put("order", i))
        }
        return JSONObject()
            .put("inputs", arr)
            .put("gap", s.gap)
            .put("background", s.background)
            .put("output_mode", s.outputMode)
            .put("format", s.format)
            .put("quality", s.quality)
            .put("max_slice_h", s.maxSliceH)
            .put("cuts", JSONArray().also { arr ->
                cuts.value.sorted().forEach { arr.put(it) }
            })
            .put("prefix", "strip")
    }

    /** Poll a job until it reaches a terminal state. */
    suspend fun awaitJob(id: Long, onUpdate: (NativeBridge.JobStatus) -> Unit): NativeBridge.JobStatus {
        while (true) {
            val status = NativeBridge.pollJob(id)
            onUpdate(status)
            if (status.isTerminal) return status
            delay(250)
        }
    }
}
