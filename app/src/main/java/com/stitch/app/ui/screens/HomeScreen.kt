package com.stitch.app.ui.screens

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.ChevronRight
import androidx.compose.material.icons.filled.Folder
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import com.stitch.app.core.NativeBridge
import com.stitch.app.data.Session
import com.stitch.app.data.StagingService
import com.stitch.app.ui.components.SectionLabel
import com.stitch.app.ui.theme.Space
import com.stitch.app.ui.tr
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** Home / Import. Editorial layout: serif title, plain import rows, one CTA. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(nav: NavHostController) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val busy = remember { mutableStateOf(false) }
    val staging = remember(context) { StagingService(context) }

    fun stageFiles(uris: List<Uri>, fromFolder: Boolean) {
        if (uris.isEmpty()) return
        busy.value = true
        Session.message.value = tr("Menyiapkan gambar..." to "Preparing images...")
        scope.launch(Dispatchers.IO) {
            try {
                val report = if (fromFolder) {
                    staging.stageFolder(uris.first(), recursive = true)
                } else {
                    staging.stageImages(uris)
                }
                Session.setInputs(report.staged.map { it.absolutePath })
                Session.naturalSort()
                withContext(Dispatchers.Main) { nav.navigate("export") }
                Session.message.value =
                    "Staged ${report.staged.size}, skipped ${report.skipped.size}"
            } catch (t: Throwable) {
                Session.logError(context, "home", t)
                Session.message.value = "Gagal: ${t.message ?: t::class.simpleName}"
            } finally {
                busy.value = false
            }
        }
    }

    val bulkLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.GetMultipleContents()
    ) { uris: List<Uri> -> stageFiles(uris, fromFolder = false) }

    val folderLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocumentTree()
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        persistPermission(context, uri)
        stageFiles(listOf(uri), fromFolder = true)
    }

    val zipLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        val archive = staging.stageArchive(uri) ?: run {
            Session.message.value = "Gagal menyalin arsip"
            return@rememberLauncherForActivityResult
        }
        if (!NativeBridge.isLoaded()) {
            Session.message.value = "Native engine tidak tersedia"
            return@rememberLauncherForActivityResult
        }
        busy.value = true
        scope.launch(Dispatchers.IO) {
            try {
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
                    Session.naturalSort()
                    withContext(Dispatchers.Main) { nav.navigate("export") }
                    Session.message.value = "ZIP: ${paths.size} gambar"
                } else {
                    Session.message.value = "ZIP gagal: ${status.error ?: status.state}"
                }
            } catch (t: Throwable) {
                Session.logError(context, "home", t)
                Session.message.value = "Gagal: ${t.message ?: t::class.simpleName}"
            } finally {
                busy.value = false
            }
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(tr("Beranda" to "Home")) },
                actions = {
                    IconButton(onClick = { nav.navigate("settings") }) {
                        Icon(
                            Icons.Filled.Settings,
                            contentDescription = tr("Pengaturan" to "Settings"),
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
                .padding(horizontal = Space.lg)
                .verticalScroll(rememberScrollState()),
        ) {
            Text(
                text = "Stitch",
                style = MaterialTheme.typography.displayMedium,
                color = MaterialTheme.colorScheme.onSurface,
            )
            Text(
                text = tr(
                    "Gabungkan halaman jadi strip vertikal, lalu potong di area aman." to
                        "Stitch pages into a vertical strip, then split at safe spots."
                ),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )

            Spacer(Modifier.height(Space.xl))
            AssistChip(
                onClick = {},
                enabled = false,
                label = {
                    Text(
                        tr("Halaman ter-import" to "Imported pages") +
                            ": ${Session.inputs.value.size}"
                    )
                },
            )

            Spacer(Modifier.height(Space.xl))
            SectionLabel(tr("Impor" to "Import"))
            Spacer(Modifier.height(Space.sm))
            ImportRow(
                title = tr("Pilih Gambar" to "Select Images"),
                subtitle = tr("Beberapa gambar sekaligus" to "Pick multiple images at once"),
                icon = Icons.Filled.PhotoLibrary,
                onClick = { bulkLauncher.launch("image/*") },
                enabled = !busy.value,
            )
            ImportRow(
                title = tr("Folder" to "Folder"),
                subtitle = tr("Ambil semua gambar dalam folder" to "Stage all images in a folder"),
                icon = Icons.Filled.Folder,
                onClick = { folderLauncher.launch(null) },
                enabled = !busy.value,
            )
            ImportRow(
                title = tr("ZIP / CBZ" to "ZIP / CBZ"),
                subtitle = tr("Ekstrak arsip komik" to "Extract a comic archive"),
                icon = Icons.Filled.Archive,
                onClick = {
                    zipLauncher.launch(
                        arrayOf("application/zip", "application/x-cbz", "application/octet-stream")
                    )
                },
                enabled = !busy.value,
            )

            Spacer(Modifier.height(Space.xl))
            if (busy.value) {
                CircularProgressIndicator()
                Spacer(Modifier.height(Space.sm))
                Text(
                    tr("Menyiapkan gambar..." to "Preparing images..."),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
            Button(
                modifier = Modifier.fillMaxWidth().height(48.dp),
                enabled = Session.inputs.value.isNotEmpty() && !busy.value,
                onClick = { nav.navigate("editor") },
            ) {
                Text(tr("Lanjut ke Editor" to "Continue to Editor"))
            }
            Spacer(Modifier.height(Space.xl))
        }
    }
}

@Composable
private fun ImportRow(
    title: String,
    subtitle: String,
    icon: ImageVector,
    onClick: () -> Unit,
    enabled: Boolean,
) {
    Column {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(min = 72.dp)
                .clickable(enabled = enabled, onClick = onClick)
                .padding(vertical = Space.md),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.primary,
                modifier = Modifier.size(24.dp),
            )
            Spacer(Modifier.size(Space.lg))
            Column(modifier = Modifier.weight(1f)) {
                Text(text = title, style = MaterialTheme.typography.titleMedium)
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Icon(
                Icons.Filled.ChevronRight,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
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
