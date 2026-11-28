package com.stitch.app.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import com.stitch.app.data.Session
import com.stitch.app.ui.screens.EditorScreen
import com.stitch.app.ui.screens.ExportScreen
import com.stitch.app.ui.screens.HomeScreen
import com.stitch.app.ui.screens.PreviewScreen
import com.stitch.app.ui.screens.SettingsScreen
import com.stitch.app.ui.theme.StitchTheme

/** Root navigation host. */
@Composable
fun StitchApp() {
    val dark = when (Session.settings.value.theme) {
        "light" -> false
        "system" -> isSystemInDarkTheme()
        else -> true
    }
    StitchTheme(dark = dark) {
        val nav = rememberNavController()
        NavHost(
            navController = nav,
            startDestination = "home",
            modifier = Modifier.fillMaxSize(),
        ) {
            composable("home") { HomeScreen(nav) }
            composable("editor") { EditorScreen(nav) }
            composable("export") { ExportScreen(nav) }
            composable("preview") { PreviewScreen(nav) }
            composable("settings") { SettingsScreen(nav) }
        }
    }
}
