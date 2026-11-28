package com.stitch.app.ui.screens

import android.content.ClipData
import android.content.ClipboardManager
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Info
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import com.stitch.app.data.CrashLogger
import com.stitch.app.data.Session
import com.stitch.app.ui.components.SectionLabel
import com.stitch.app.ui.theme.AppShape
import com.stitch.app.ui.theme.Space
import com.stitch.app.ui.tr

/** Settings: display, language, defaults, safe-cut and about (FR-13). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(nav: NavHostController) {
    val context = LocalContext.current
    val s = Session.settings.value
    val customH = remember { mutableStateOf(s.maxSliceH.toString()) }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(tr("Pengaturan" to "Settings")) },
                navigationIcon = {
                    IconButton(onClick = { nav.popBackStack() }) {
                        Icon(
                            Icons.AutoMirrored.Filled.ArrowBack,
                            contentDescription = tr("Kembali" to "Back"),
                        )
                    }
                },
            )
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(horizontal = 16.dp)
                .verticalScroll(rememberScrollState()),
        ) {
            Text(
                tr("Preferensi" to "Preferences"),
                style = MaterialTheme.typography.displaySmall,
            )
            Spacer(Modifier.height(Space.sm))
            SectionLabel(tr("Tampilan" to "Display"))
            Spacer(Modifier.height(8.dp))
            SettingsCard(tr("Tampilan" to "Display")) {
                Text(tr("Tema" to "Theme"), style = MaterialTheme.typography.titleSmall)
                Spacer(Modifier.height(8.dp))
                Segmented(
                    labels = listOf("dark", "light", "system"),
                    selected = s.theme,
                ) { value -> Session.updateSettings(context) { it.copy(theme = value) } }
            }

            Spacer(Modifier.height(16.dp))
            SectionLabel(tr("Bahasa" to "Language"))
            Spacer(Modifier.height(8.dp))
            SettingsCard(tr("Bahasa" to "Language")) {
                Segmented(
                    labels = listOf("id", "en"),
                    selected = s.language,
                ) { value -> Session.updateSettings(context) { it.copy(language = value) } }
            }

            Spacer(Modifier.height(16.dp))
            SectionLabel(tr("Default output" to "Default output"))
            Spacer(Modifier.height(8.dp))
            SettingsCard(tr("Default output" to "Default output")) {
                Text(
                    tr("Maks tinggi potongan" to "Max slice height"),
                    style = MaterialTheme.typography.titleSmall,
                )
                Spacer(Modifier.height(8.dp))
                Segmented(
                    labels = listOf("1280", "4000", "8000", "10000"),
                    selected = s.maxSliceH.toString(),
                ) { value ->
                    value.toIntOrNull()?.let { h ->
                        Session.updateSettings(context) { it.copy(maxSliceH = h) }
                    }
                }
                Spacer(Modifier.height(8.dp))
                OutlinedTextField(
                    value = customH.value,
                    onValueChange = { customH.value = it },
                    label = { Text(tr("Tinggi custom (px)" to "Custom height (px)")) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    modifier = Modifier.fillMaxWidth(),
                )
                Spacer(Modifier.height(8.dp))
                Text("${tr("Kualitas default" to "Default quality")}: ${s.quality}")
                Slider(
                    value = s.quality.toFloat(),
                    onValueChange = { v ->
                        Session.updateSettings(context) { it.copy(quality = v.toInt()) }
                    },
                    valueRange = 1f..100f,
                    modifier = Modifier.fillMaxWidth(),
                )
            }

            Spacer(Modifier.height(16.dp))
            SectionLabel(tr("Safe-cut" to "Safe-cut"))
            Spacer(Modifier.height(8.dp))
            SettingsCard(tr("Safe-cut" to "Safe-cut")) {
                Text(
                    tr("Sensitivitas" to "Sensitivity"),
                    style = MaterialTheme.typography.titleSmall,
                )
                Spacer(Modifier.height(8.dp))
                Segmented(
                    labels = listOf("low", "medium", "high"),
                    selected = s.sensitivity,
                ) { value -> Session.updateSettings(context) { it.copy(sensitivity = value) } }
            }

            Spacer(Modifier.height(16.dp))
            SectionLabel(tr("Tentang" to "About"))
            Spacer(Modifier.height(8.dp))
            SettingsCard(tr("Tentang" to "About")) {
                ListItem(
                    headlineContent = { Text("Stitch Mobile 1.0.0") },
                    supportingContent = {
                        Text(tr("Offline, tanpa izin INTERNET" to "Offline, no INTERNET permission"))
                    },
                    leadingContent = { Icon(Icons.Filled.Info, contentDescription = null) },
                )
            }

            Session.lastCrash.value?.let { log ->
                Spacer(Modifier.height(16.dp))
                SectionLabel(tr("Error terakhir" to "Last error"))
                Spacer(Modifier.height(8.dp))
                SettingsCard(tr("Error terakhir" to "Last error")) {
                    SelectionContainer {
                        Text(
                            text = log,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.error,
                        )
                    }
                    Spacer(Modifier.height(8.dp))
                    Row {
                        Button(onClick = {
                            val clipboard = context.getSystemService(ClipboardManager::class.java)
                            clipboard?.setPrimaryClip(ClipData.newPlainText("stitch-error", log))
                            Session.message.value = tr("Tersalin" to "Copied")
                        }) { Text(tr("Salin" to "Copy")) }
                        Spacer(Modifier.width(8.dp))
                        Button(onClick = {
                            CrashLogger.clear(context)
                            Session.lastCrash.value = null
                        }) { Text(tr("Hapus" to "Clear")) }
                    }
                }
            }
            Spacer(Modifier.height(24.dp))
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Segmented(
    labels: List<String>,
    selected: String,
    onSelect: (String) -> Unit,
) {
    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
        labels.forEachIndexed { i, label ->
            SegmentedButton(
                selected = label == selected,
                onClick = { onSelect(label) },
                shape = SegmentedButtonDefaults.itemShape(i, labels.size),
            ) { Text(label) }
        }
    }
}

@Composable
private fun SettingsCard(title: String, content: @Composable () -> Unit) {
    Card(
        shape = AppShape.Card,
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(text = title, style = MaterialTheme.typography.titleMedium)
            Spacer(Modifier.height(12.dp))
            content()
        }
    }
}
