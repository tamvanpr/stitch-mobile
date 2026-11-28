package com.stitch.app.ui.screens

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import com.stitch.app.core.NativeBridge
import com.stitch.app.data.Session
import com.stitch.app.data.StagingService
import com.stitch.app.ui.tr
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** Home / Import screen (PRD §9.1): bulk, folder and ZIP import. */
@Composable
fun HomeScreen(nav: NavHostController) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val busy = remember { mutableStateOf(false) }
    val staging = remember(context) { StagingService(context) }

    val bulkLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.GetMultipleContents()
    ) { uris: List<Uri> ->
        if (uris.isEmpty()) return@rememberLauncherForActivityResult
        busy.value = true
        val report = staging.stageImages(uris)
        Session.setInputs(report.staged.sortedBy { it.name.lowercase() }.map { it.absolutePath })
        Session.message.value = "Staged ${report.staged.size}, skipped ${report.skipped.size}"
        busy.value = false
    }

    val folderLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree()
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        persistPermission(context, uri)
        busy.value = true
        val report = staging.stageFolder(uri, recursive = true)
        Session.setInputs(report.staged.map { it.absolutePath })
        Session.message.value = "Staged ${report.staged.size}, skipped ${report.skipped.size}"
        busy.value = false
    }

    val zipLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        val archive = staging.stageArchive(uri) ?: run {
            Session.message.value = "Gagal menyalin arsip / failed to copy archive"
            return@rememberLauncherForActivityResult
        }
        if (!NativeBridge.isLoaded()) {
            Session.message.value = "Native engine tidak tersedia / engine unavailable"
            return@rememberLauncherForActivityResult
        }
        busy.value = true
        scope.launch {
            val params = JSONObject()
                .put("archive", archive)
                .put("out_dir", staging.inputsDir.absolutePath)
            val id = NativeBridge.startJob(NativeBridge.JobKind.UNZIP, params)
            val status = Session.awaitJob(id) { Session.jobStatus.value = it }
            if (status.state == "done") {
                val extracted = JSONObject(status.result ?: "{}").optJSONArray("extracted")
                    ?: JSONArray()
                val paths = (0 until extracted.length()).map { extracted.optString(it) }
                Session.setInputs(paths)
                Session.message.value = "ZIP: ${paths.size} gambar"
            } else {
                Session.message.value = "ZIP gagal / failed: ${status.error ?: status.state}"
            }
            busy.value = false
        }
    }

    Scaffold { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding)
                .padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(text = tr("Stitch Mobile" to "Stitch Mobile"), style = MaterialTheme.typography.headlineLarge)
            Text(
                text = tr(
                    "Gabungkan gambar jadi strip vertikal, lalu potong di area aman." to
                        "Stitch images into a vertical strip, then split at safe spots."
                ),
                style = MaterialTheme.typography.bodyMedium,
            )

            Spacer(Modifier.height(28.dp))

            Button(
                modifier = Modifier.fillMaxSize().weight(1f),
                enabled = !busy.value,
                onClick = { bulkLauncher.launch("image/*") },
            ) {
                Text(tr("Pilih Gambar (banyak)" to "Select Images (multiple)"))
            }
            Button(
                modifier = Modifier.fillMaxSize().weight(1f),
                enabled = !busy.value,
                onClick = { folderLauncher.launch(null) },
            ) {
                Text(tr("Folder (SAF)" to "Folder (SAF)"))
            }
            Button(
                modifier = Modifier.fillMaxSize().weight(1f),
                enabled = !busy.value,
                onClick = {
                    zipLauncher.launch(
                        arrayOf("application/zip", "application/x-cbz", "application/octet-stream")
                    )
                },
            ) {
                Text(tr("ZIP / CBZ" to "ZIP / CBZ"))
            }

            Spacer(Modifier.height(16.dp))
            if (busy.value) CircularProgressIndicator()
            Text(text = Session.message.value, style = MaterialTheme.typography.bodySmall)
            Text(
                text = tr("Halaman ter-import" to "Imported pages") + ": ${Session.inputs.value.size}",
                style = MaterialTheme.typography.titleMedium,
            )
            Button(
                enabled = Session.inputs.value.isNotEmpty(),
                onClick = { nav.navigate("editor") },
            ) {
                Text(tr("Lanjut ke Editor" to "Continue to Editor"))
            }
            Button(onClick = { nav.navigate("settings") }) {
                Text(tr("Pengaturan" to "Settings"))
            }
        }
    }
}

private fun persistPermission(context: Context, uri: Uri) {
    try {
        context.contentResolver.takePersistableUriPermission(
            uri,
            Intent.FLAG_GRANT_READ_URI_PERMISSION,
        )
    } catch (_: SecurityException) {
        // Some providers do not grant persistable permission.
    }
}
