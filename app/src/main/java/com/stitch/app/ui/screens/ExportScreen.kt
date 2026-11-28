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
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import com.stitch.app.core.NativeBridge
import com.stitch.app.data.ExportService
import com.stitch.app.data.Session
import com.stitch.app.data.StagingService
import com.stitch.app.ui.tr
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Export / Result screen (PRD §9.4): render, progress, cancel, SAF commit. */
@Composable
fun ExportScreen(nav: NavHostController) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val staging = remember(context) { StagingService(context) }
    val status = Session.jobStatus.value
    val busy = status.state == "queued" || status.state == "running"
    val s = Session.settings.value

    val folderLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree()
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        val files = Session.resultFiles.value.map { File(it) }
        val written = staging.exportToFolder(uri, files)
        Session.message.value = "Exported $written file(s)"
    }

    val zipLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.CreateDocument("application/zip")
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        val files = Session.resultFiles.value.map { File(it) }
        val written = staging.exportToZip(uri, files)
        Session.message.value = "ZIP wrote $written file(s)"
    }

    fun startExport() {
        if (!NativeBridge.isLoaded()) {
            Session.message.value = "Native engine tidak tersedia / engine unavailable"
            return
        }
        val outDir = File(context.cacheDir, "out")
        outDir.deleteRecursively()
        outDir.mkdirs()
        val params = Session.planJson().put("out_dir", outDir.absolutePath)
        Session.resultFiles.value = emptyList()
        Session.jobId.value = NativeBridge.startJob(NativeBridge.JobKind.STITCH, params)
        ExportService.start(context)
        scope.launch {
            val result = Session.awaitJob(Session.jobId.value) { Session.jobStatus.value = it }
            ExportService.stop(context)
            if (result.state == "done") {
                val arr = JSONObject(result.result ?: "{}").optJSONArray("files") ?: JSONArray()
                Session.resultFiles.value = (0 until arr.length()).map { arr.optString(it) }
                Session.stripPath.value = Session.resultFiles.value
                    .firstOrNull { File(it).name.contains("_000.") } ?: ""
                Session.message.value = "Selesai / done: ${Session.resultFiles.value.size} file(s)"
            } else {
                Session.message.value = "Gagal / failed: ${result.error ?: result.state}"
            }
        }
    }

    Scaffold { padding ->
        Column(
            modifier = Modifier.fillMaxSize().padding(padding).padding(16.dp),
        ) {
            Text(tr("Ekspor" to "Export"), style = MaterialTheme.typography.headlineMedium)
            Text(
                tr("Halaman" to "Pages") + ": ${Session.inputs.value.size}",
                style = MaterialTheme.typography.bodyMedium,
            )

            Spacer(Modifier.height(12.dp))
            Text(tr("Lebar output" to "Output width"))
            Row {
                listOf(720, 800, 940, 1080).forEach { w ->
                    Button(
                        modifier = Modifier.padding(end = 4.dp),
                        onClick = { Session.updateSettings(context) { it.copy(width = w) } },
                    ) { Text(if (s.width == w) "[$w]" else "$w") }
                }
            }
            Text(tr("Maks tinggi per potongan" to "Max height per slice"))
            Row {
                listOf(1280, 4000, 8000, 10_000).forEach { h ->
                    Button(
                        modifier = Modifier.padding(end = 4.dp),
                        onClick = { Session.updateSettings(context) { it.copy(maxSliceH = h) } },
                    ) { Text(if (s.maxSliceH == h) "[$h]" else "$h") }
                }
            }
            Text(tr("Format" to "Format"))
            Row {
                listOf("jpeg", "webp", "png").forEach { f ->
                    Button(
                        modifier = Modifier.padding(end = 4.dp),
                        onClick = { Session.updateSettings(context) { it.copy(format = f) } },
                    ) { Text(if (s.format == f) "[$f]" else f) }
                }
            }
            Text(tr("Mode output" to "Output mode"))
            Row {
                listOf("strip", "slices", "both").forEach { m ->
                    Button(
                        modifier = Modifier.padding(end = 4.dp),
                        onClick = { Session.updateSettings(context) { it.copy(outputMode = m) } },
                    ) { Text(if (s.outputMode == m) "[$m]" else m) }
                }
            }
            Text(tr("Kualitas" to "Quality") + ": ${s.quality}")
            Slider(
                value = s.quality.toFloat(),
                onValueChange = { v -> Session.updateSettings(context) { it.copy(quality = v.toInt()) } },
                valueRange = 1f..100f,
                modifier = Modifier.fillMaxWidth(),
            )

            if (busy || status.progress > 0f) {
                LinearProgressIndicator(
                    progress = { status.progress },
                    modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                )
                Text("${status.state} ${(status.progress * 100).toInt()}%")
            }

            Spacer(Modifier.height(12.dp))
            Button(
                enabled = Session.inputs.value.isNotEmpty() && !busy,
                onClick = { startExport() },
            ) {
                Text(tr("Mulai Ekspor" to "Start Export"))
            }
            if (busy) {
                Button(onClick = { NativeBridge.cancelJob(Session.jobId.value) }) {
                    Text(tr("Batal" to "Cancel"))
                }
            }
            Text(Session.message.value, style = MaterialTheme.typography.bodySmall)

            if (Session.stripPath.value.isNotBlank()) {
                Button(onClick = { nav.navigate("preview") }) {
                    Text(tr("Atur potongan (preview)" to "Adjust cuts (preview)"))
                }
            }
            if (Session.resultFiles.value.isNotEmpty()) {
                Button(onClick = { folderLauncher.launch(null) }) {
                    Text(tr("Simpan ke folder" to "Save to folder"))
                }
                Button(onClick = { zipLauncher.launch("stitch-output.zip") }) {
                    Text(tr("Simpan sebagai ZIP" to "Save as ZIP"))
                }
            }

            Button(onClick = { nav.popBackStack() }) {
                Text(tr("Kembali" to "Back"))
            }
        }
    }
}
