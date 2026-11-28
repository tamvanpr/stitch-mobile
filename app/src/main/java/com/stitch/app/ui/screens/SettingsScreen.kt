package com.stitch.app.ui.screens

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import com.stitch.app.data.Session
import com.stitch.app.ui.tr

/** Settings (FR-13): theme, language, default preset, quality, safe-cut. */
@Composable
fun SettingsScreen(nav: NavHostController) {
    val context = LocalContext.current
    val s = Session.settings.value
    val customH = remember { mutableStateOf(s.maxSliceH.toString()) }

    Scaffold { padding ->
        Column(
            modifier = Modifier.fillMaxSize().padding(padding).padding(16.dp),
        ) {
            Text(tr("Pengaturan" to "Settings"), style = MaterialTheme.typography.headlineMedium)

            Spacer(Modifier.height(12.dp))
            Text(tr("Tema" to "Theme"))
            Row {
                listOf("dark", "light", "system").forEach { t ->
                    Button(
                        modifier = Modifier.padding(end = 4.dp),
                        onClick = { Session.updateSettings(context) { it.copy(theme = t) } },
                    ) { Text(if (s.theme == t) "[$t]" else t) }
                }
            }

            Text(tr("Bahasa" to "Language"))
            Row {
                listOf("id", "en").forEach { l ->
                    Button(
                        modifier = Modifier.padding(end = 4.dp),
                        onClick = { Session.updateSettings(context) { it.copy(language = l) } },
                    ) { Text(if (s.language == l) "[$l]" else l) }
                }
            }

            Text(tr("Maks tinggi potongan" to "Max slice height"))
            Row {
                listOf(1280, 4000, 8000, 10_000).forEach { h ->
                    Button(
                        modifier = Modifier.padding(end = 4.dp),
                        onClick = { Session.updateSettings(context) { it.copy(maxSliceH = h) } },
                    ) { Text(if (s.maxSliceH == h) "[$h]" else "$h") }
                }
            }
            OutlinedTextField(
                value = customH.value,
                onValueChange = { customH.value = it },
                label = { Text(tr("Tinggi custom (px)" to "Custom height (px)")) },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                modifier = Modifier.fillMaxWidth(),
            )
            Button(onClick = {
                customH.value.toIntOrNull()?.let { h ->
                    if (h > 0) Session.updateSettings(context) { it.copy(maxSliceH = h) }
                }
            }) {
                Text(tr("Pakai tinggi custom" to "Use custom height"))
            }

            Text(tr("Jarak antar gambar" to "Gap between images") + ": ${s.gap} px")
            Row {
                listOf(0, 4, 10, 20).forEach { g ->
                    Button(
                        modifier = Modifier.padding(end = 4.dp),
                        onClick = { Session.updateSettings(context) { it.copy(gap = g) } },
                    ) { Text(if (s.gap == g) "[$g]" else "$g") }
                }
            }

            Text(tr("Sensitivitas safe-cut" to "Safe-cut sensitivity"))
            Row {
                listOf("low", "medium", "high").forEach { v ->
                    Button(
                        modifier = Modifier.padding(end = 4.dp),
                        onClick = { Session.updateSettings(context) { it.copy(sensitivity = v) } },
                    ) { Text(if (s.sensitivity == v) "[$v]" else v) }
                }
            }

            Text(tr("Kualitas default" to "Default quality") + ": ${s.quality}")
            Spacer(Modifier.height(16.dp))
            Button(onClick = { nav.popBackStack() }) {
                Text(tr("Kembali" to "Back"))
            }
        }
    }
}
