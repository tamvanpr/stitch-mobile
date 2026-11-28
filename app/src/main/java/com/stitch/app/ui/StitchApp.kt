package com.stitch.app.ui

import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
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
import com.stitch.app.ui.theme.Motion
import com.stitch.app.ui.theme.StitchTheme
import com.stitch.app.ui.theme.motionMs

/** Root navigation with one global snackbar host. */
@Composable
fun StitchApp() {
    val dark = when (Session.settings.value.theme) {
        "light" -> false
        "system" -> isSystemInDarkTheme()
        else -> true
    }
    StitchTheme(dark = dark) {
        val nav = rememberNavController()
        val snackbar = remember { SnackbarHostState() }
        val transitionMs = motionMs(Motion.Standard)
        LaunchedEffect(Session.message.value) {
            val message = Session.message.value
            if (message.isNotBlank()) {
                snackbar.showSnackbar(message)
                Session.message.value = ""
            }
        }
        Scaffold(
            snackbarHost = { SnackbarHost(snackbar) },
        ) { padding ->
            NavHost(
                navController = nav,
                startDestination = "home",
                modifier = Modifier.padding(padding).fillMaxSize(),
                enterTransition = { enter(transitionMs) },
                exitTransition = { exit(transitionMs) },
                popEnterTransition = { enter(transitionMs) },
                popExitTransition = { exit(transitionMs) },
            ) {
                composable("home") { HomeScreen(nav) }
                composable("editor") { EditorScreen(nav) }
                composable("export") { ExportScreen(nav) }
                composable("preview") { PreviewScreen(nav) }
                composable("settings") { SettingsScreen(nav) }
            }
        }
    }
}

private fun enter(ms: Int): EnterTransition = fadeIn(animationSpec = tween(ms))

private fun exit(ms: Int): ExitTransition = fadeOut(animationSpec = tween(ms))
