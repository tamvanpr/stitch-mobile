package com.stitch.app.ui.screens

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController

/**
 * Export / Result screen (PRD §9.4). M2: shows last export. M3+: progress
 * per stage + cancel + share.
 */
@Composable
fun ExportScreen(nav: NavHostController) {
    Scaffold { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(24.dp),
        ) {
            Text(text = "Export", style = MaterialTheme.typography.headlineMedium)
            Text(
                text = "No exports yet. Import pages and run a stitch to get started.",
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.padding(vertical = 16.dp),
            )
            Button(onClick = { nav.popBackStack() }) {
                Text("Back")
            }
        }
    }
}
