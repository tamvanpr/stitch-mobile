package com.stitch.app.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/**
 * Material 3 theme, purple primary (#6750A4), dark default (PRD §9).
 */

// Dark (default)
val PurpleDark = Color(0xFFD0BCFF)
val OnDarkSurface = Color(0xFFE6E0E9)
val DarkSurface = Color(0xFF1D1B20)
val DarkBackground = Color(0xFF141218)

// Light
val PurpleLight = Color(0xFF6750A4)
val OnLightSurface = Color(0xFF1D1B20)
val LightSurface = Color(0xFFF7F2FA)

private val DarkScheme = darkColorScheme(
    primary = PurpleDark,
    surface = DarkSurface,
    background = DarkBackground,
    onSurface = OnDarkSurface,
)

private val LightScheme = lightColorScheme(
    primary = PurpleLight,
    surface = LightSurface,
    onSurface = OnLightSurface,
)

@Composable
fun StitchTheme(
    dark: Boolean = isSystemInDarkTheme(),
    content: @Composable () -> Unit,
) {
    // M0: dark default per PRD. M4 adds settings-driven theme (dark/light/system).
    MaterialTheme(
        colorScheme = DarkScheme,
        content = content,
    )
}
