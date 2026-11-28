package com.stitch.app.ui.theme

import android.provider.Settings
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext

/** Motion durations, short for this direction and zero when the user disables animation. */
object Motion {
    const val Micro = 100
    const val Standard = 200
    const val Emphasized = 300
}

@Composable
fun motionMs(base: Int): Int {
    val context = LocalContext.current
    val scale = try {
        Settings.Global.getFloat(
            context.contentResolver,
            Settings.Global.ANIMATOR_DURATION_SCALE,
            1f,
        )
    } catch (_: Throwable) {
        1f
    }
    return if (scale <= 0.01f) 0 else (base * scale).toInt().coerceAtLeast(0)
}
