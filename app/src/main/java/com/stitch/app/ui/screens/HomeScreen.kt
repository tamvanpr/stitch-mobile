package com.stitch.app.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController

/**
 * Home / Import screen (PRD §9.1). M2: three large import actions +
 * settings. M3+: adds split-preview and result destinations.
 */
@Composable
fun HomeScreen(nav: NavHostController) {
    Scaffold { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = "Stitch Mobile",
                style = MaterialTheme.typography.headlineLarge,
            )
            Text(
                text = "Import pages, stitch, smart-split, export",
                style = MaterialTheme.typography.bodyMedium,
            )

            Spacer(modifier = Modifier.height(32.dp))

            Button(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(8.dp),
                onClick = { /* M2: launch SAF OpenMultipleDocuments */ },
            ) {
                Text("Pilih Gambar (bulk)", modifier = Modifier.padding(8.dp))
            }
            Button(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(8.dp),
                onClick = { /* M2: launch SAF folder */ },
            ) {
                Text("Folder (SAF)", modifier = Modifier.padding(8.dp))
            }
            Button(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(8.dp),
                onClick = { /* M2: launch SAF document */ },
            ) {
                Text("ZIP / CBZ", modifier = Modifier.padding(8.dp))
            }

            Spacer(modifier = Modifier.height(24.dp))

            Text(
                text = "Settings",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier
                    .clickable { nav.navigate("settings") }
                    .padding(8.dp),
            )
        }
    }
}
