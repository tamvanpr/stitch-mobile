package com.stitch.app.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.Visibility
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import com.stitch.app.core.NativeBridge
import com.stitch.app.data.Session
import com.stitch.app.data.StagingService
import com.stitch.app.ui.components.SectionLabel
import com.stitch.app.ui.theme.AppShape
import com.stitch.app.ui.theme.Space
import com.stitch.app.ui.tr
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Export setup, progress, cancel and SAF commit (PRD §9.4). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ExportScreen(nav: NavHostController) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val staging = remember(context) { StagingService(context) }
    val customH = remember { mutableStateOf(Session.settings.value.maxSliceH.toString()) }
    val customBg = remember { mutableStateOf(Session.settings.value.background) }
    val status = Session.jobStatus.value
    val s = Session.settings.value
    val busy = status.state == "queued" || status.state == "running"

    val folderLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree()
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        val files = Session.resultFiles.value.map { File(it) }
        Session.message.value = "Exported ${staging.exportToFolder(uri, files)} file(s)"
    }

    val zipLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/zip")
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        val files = Session.resultFiles.value.map { File(it) }
        Session.message.value = "ZIP wrote ${staging.exportToZip(uri, files)} file(s)"
    }

    fun startExport() {
        if (!NativeBridge.isLoaded()) {
            Session.message.value = "Native engine tidak tersedia"
            return
        }
        try {
            val outDir = File(context.cacheDir, "out")
            outDir.deleteRecursively()
            outDir.mkdirs()
            val params = JSONObject()
                .put("plan", Session.planJson())
                .put("out_dir", outDir.absolutePath)
                .put("sensitivity", s.sensitivity)
            Session.resultFiles.value = emptyList()
            Session.stripPath.value = ""
            val id = NativeBridge.startJob(NativeBridge.JobKind.STITCH, params)
            if (id <= 0) {
                Session.message.value = "Gagal memulai job stitch"
                return
            }
            Session.jobId.value = id
            scope.launch {
                try {
                    val result = Session.awaitJob(id) { Session.jobStatus.value = it }
                    if (result.state == "done") {
                        val arr = JSONObject(result.result ?: "{}").optJSONArray("files")
                            ?: JSONArray()
                        Session.resultFiles.value = (0 until arr.length()).map { arr.optString(it) }
                        Session.stripPath.value = Session.resultFiles.value
                            .firstOrNull { File(it).name.contains("_000.") } ?: ""
                        val warnings = JSONObject(result.result ?: "{}")
                            .optJSONArray("warnings") ?: JSONArray()
                        val note = (0 until warnings.length()).joinToString(" ") {
                            warnings.optString(it)
                        }
                        Session.message.value =
                            "Selesai: ${Session.resultFiles.value.size} file" +
                                if (note.isNotBlank()) " | $note" else ""
                    } else {
                        Session.message.value = "Gagal: ${result.error ?: result.state}"
                    }
                } catch (t: Throwable) {
                    Session.logError(context, "export", t)
                    Session.message.value = "Error: ${t.message ?: t::class.simpleName}"
                }
            }
        } catch (t: Throwable) {
            Session.logError(context, "export-start", t)
            Session.message.value = "Error: ${t.message ?: t::class.simpleName}"
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(tr("Ekspor" to "Export")) },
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
        Column(modifier = Modifier.fillMaxSize().padding(padding).padding(horizontal = 16.dp)) {
            Column(
                modifier = Modifier.weight(1f).verticalScroll(rememberScrollState()),
            ) {
                Text(
                    tr("Siapkan ekspor" to "Prepare export"),
                    style = MaterialTheme.typography.displaySmall,
                )
                Spacer(Modifier.height(Space.sm))
                SectionLabel(tr("Output" to "Output"))
                Spacer(Modifier.height(Space.sm))
                SectionCard(tr("Output gambar" to "Image output")) {
                    Text(
                        tr("Format" to "Format"),
                        style = MaterialTheme.typography.titleSmall,
                    )
                    Spacer(Modifier.height(8.dp))
                    val formats = listOf("jpeg", "webp", "png")
                    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                        formats.forEachIndexed { i, f ->
                            SegmentedButton(
                                selected = s.format == f,
                                onClick = { Session.updateSettings(context) { it.copy(format = f) } },
                                shape = SegmentedButtonDefaults.itemShape(i, formats.size),
                            ) { Text(f.uppercase()) }
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                    Text("${tr("Kualitas" to "Quality")}: ${s.quality}")
                    Slider(
                        value = s.quality.toFloat(),
                        onValueChange = { v ->
                            Session.updateSettings(context) { it.copy(quality = v.toInt()) }
                        },
                        valueRange = 1f..100f,
                        enabled = s.format != "png",
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Text(
                        tr("Lebar mengikuti gambar terbesar." to "Width follows the widest image."),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }

                Spacer(Modifier.height(16.dp))
                Button(
                    modifier = Modifier.fillMaxWidth().height(48.dp),
                    onClick = { nav.navigate("editor") },
                ) {
                    Text(tr("Atur urutan halaman" to "Reorder pages"))
                }

                Spacer(Modifier.height(16.dp))
                SectionLabel(tr("Potongan" to "Slices"))
                Spacer(Modifier.height(Space.sm))
                SectionCard(tr("Potongan" to "Slices")) {
                    Text(
                        tr("Panjang maks per potongan (px)" to "Max slice length (px)"),
                        style = MaterialTheme.typography.titleSmall,
                    )
                    Spacer(Modifier.height(8.dp))
                    val heights = listOf(1280, 4000, 8000, 10_000)
                    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                        heights.forEachIndexed { i, h ->
                            SegmentedButton(
                                selected = s.maxSliceH == h,
                                onClick = { Session.updateSettings(context) { it.copy(maxSliceH = h) } },
                                shape = SegmentedButtonDefaults.itemShape(i, heights.size),
                            ) { Text("$h") }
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
                    Button(onClick = {
                        customH.value.toIntOrNull()?.let { h ->
                            if (h > 0) Session.updateSettings(context) { it.copy(maxSliceH = h) }
                        }
                    }) { Text(tr("Pakai tinggi custom" to "Use custom height")) }
                }

                Spacer(Modifier.height(16.dp))
                SectionLabel(tr("Mode" to "Mode"))
                Spacer(Modifier.height(Space.sm))
                SectionCard(tr("Mode output" to "Output mode")) {
                    val modes = listOf("strip", "slices", "both")
                    SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                        modes.forEachIndexed { i, m ->
                            SegmentedButton(
                                selected = s.outputMode == m,
                                onClick = { Session.updateSettings(context) { it.copy(outputMode = m) } },
                                shape = SegmentedButtonDefaults.itemShape(i, modes.size),
                            ) { Text(m) }
                        }
                    }
                }

                Spacer(Modifier.height(16.dp))
                SectionLabel(tr("Tata letak" to "Layout"))
                Spacer(Modifier.height(Space.sm))
                SectionCard(tr("Jarak & latar" to "Gap & background")) {
                    Text(
                        tr("Jarak antar gambar" to "Gap between images") + ": ${s.gap} px",
                        style = MaterialTheme.typography.titleSmall,
                    )
                    Row {
                        listOf(0, 4, 10, 20).forEach { gap ->
                            FilterChip(
                                selected = s.gap == gap,
                                onClick = { Session.updateSettings(context) { it.copy(gap = gap) } },
                                label = { Text("$gap") },
                                modifier = Modifier.padding(end = 4.dp),
                            )
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                    Row {
                        listOf("#FFFFFF", "#000000").forEach { color ->
                            FilterChip(
                                selected = s.background.equals(color, ignoreCase = true),
                                onClick = {
                                    Session.updateSettings(context) { it.copy(background = color) }
                                },
                                label = {
                                    Text(if (color == "#FFFFFF") tr("Putih" to "White") else tr("Hitam" to "Black"))
                                },
                                modifier = Modifier.padding(end = 4.dp),
                            )
                        }
                    }
                    OutlinedTextField(
                        value = customBg.value,
                        onValueChange = { customBg.value = it },
                        label = { Text(tr("Warna latar #RRGGBB" to "Background #RRGGBB")) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Button(onClick = {
                        Session.updateSettings(context) { it.copy(background = customBg.value) }
                    }) { Text(tr("Pakai warna" to "Use color")) }
                }

                if (Session.resultFiles.value.isNotEmpty()) {
                    Spacer(Modifier.height(16.dp))
                    SectionLabel(tr("Hasil" to "Result"))
                    Spacer(Modifier.height(Space.sm))
                    SectionCard(tr("Hasil" to "Result")) {
                        val totalKb = Session.resultFiles.value.sumOf { File(it).length() } / 1024
                        Text(
                            tr("${Session.resultFiles.value.size} file, ${totalKb} KB" to
                                "${Session.resultFiles.value.size} files, ${totalKb} KB"),
                            style = MaterialTheme.typography.bodyMedium,
                        )
                        Spacer(Modifier.height(8.dp))
                        Button(onClick = { folderLauncher.launch(null) }) {
                            Icon(Icons.Filled.Folder, contentDescription = null)
                            Spacer(Modifier.size(8.dp))
                            Text(tr("Simpan ke folder" to "Save to folder"))
                        }
                        Button(onClick = { zipLauncher.launch("stitch-output.zip") }) {
                            Icon(Icons.Filled.PhotoLibrary, contentDescription = null)
                            Spacer(Modifier.size(8.dp))
                            Text(tr("Simpan ZIP" to "Save ZIP"))
                        }
                        if (Session.stripPath.value.isNotBlank()) {
                            Button(onClick = { nav.navigate("preview") }) {
                                Icon(Icons.Filled.Visibility, contentDescription = null)
                                Spacer(Modifier.size(8.dp))
                                Text(tr("Atur potongan" to "Adjust cuts"))
                            }
                        }
                    }
                }
                Spacer(Modifier.height(24.dp))
            }

            if (busy || status.progress > 0f) {
                LinearProgressIndicator(
                    progress = { status.progress },
                    modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                )
                Text(
                    "${status.state}: ${(status.progress * 100).toInt()}%",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    modifier = Modifier.fillMaxWidth().height(48.dp),
                    enabled = Session.inputs.value.isNotEmpty() && !busy,
                    onClick = { startExport() },
                ) {
                    Text(tr("Mulai Ekspor" to "Start Export"))
                }
            }
            if (busy) {
                Button(
                    modifier = Modifier.fillMaxWidth().height(48.dp),
                    onClick = { NativeBridge.cancelJob(Session.jobId.value) },
                ) {
                    Text(tr("Batal" to "Cancel"))
                }
            }
        }
    }
}

@Composable
private fun SectionCard(title: String, content: @Composable () -> Unit) {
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
