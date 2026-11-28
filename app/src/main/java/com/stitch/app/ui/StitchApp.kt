package com.stitch.app.ui


import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import com.stitch.app.ui.screens.ExportScreen
import com.stitch.app.ui.screens.HomeScreen
import com.stitch.app.ui.screens.SettingsScreen

/**
 * Root navigation host (M2). M3+ adds SplitPreview and Result.
 */
@Composable
fun StitchApp() {
    val nav = rememberNavController()
    NavHost(
        navController = nav,
        startDestination = "home",
        modifier = Modifier.fillMaxSize(),
    ) {
        composable("home") { HomeScreen(nav) }
        composable("settings") { SettingsScreen(nav) }
        composable("export") { ExportScreen(nav) }
    }
}
