package com.stitch.app

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.activity.compose.setContent
import com.stitch.app.ui.StitchApp

/**
 * Single-activity host for all Compose screens.
 * M0: boot splash showing native-engine status. M2+: Navigation-Compose.
 */
class MainActivity : ComponentActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen()
        super.onCreate(savedInstanceState)
        setContent {
            StitchApp()
        }
    }
}
