package com.stitch.app.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.stitch.app.core.NativeBridge

/**
 * Root Compose surface. M0: shows engine status. M2+: Navigation host.
 */
@Composable
fun StitchApp() {
    val probe = NativeBridge.probe(inputs = emptyList())

    Scaffold { padding ->
        Column(
            modifier = androidx.compose.foundation.layout.padding(padding)
                .fillMaxSize(),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = "Stitch Mobile",
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.Bold,
            )
            Spacer(height = 8.dp)
            Text(
                text = probe.summary,
                style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}
