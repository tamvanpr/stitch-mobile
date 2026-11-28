package com.stitch.app.ui.screens

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import coil3.compose.AsyncImage
import com.stitch.app.data.Session
import com.stitch.app.ui.tr
import java.io.File

/** Editor (FR-04): thumbnails, natural sort, reorder, remove, reverse. */
@Composable
fun EditorScreen(nav: NavHostController) {
    Scaffold { padding ->
        Column(
            modifier = Modifier.fillMaxSize().padding(padding).padding(16.dp),
        ) {
            Text(tr("Editor Halaman" to "Page Editor"), style = MaterialTheme.typography.headlineMedium)
            Text(
                tr("Urutan hasil = urutan di bawah ini" to "Output order = the order below"),
                style = MaterialTheme.typography.bodyMedium,
            )
            Spacer(Modifier.height(12.dp))

            Row {
                Button(onClick = { Session.naturalSort() }) {
                    Text(tr("Sort alami" to "Natural sort"))
                }
                Button(onClick = { Session.reverse() }) {
                    Text(tr("Balik urutan" to "Reverse"))
                }
            }

            LazyColumn(modifier = Modifier.weight(1f)) {
                itemsIndexed(Session.inputs.value, key = { _, path -> path }) { index, path ->
                    Row(
                        modifier = Modifier.padding(vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text("${index + 1}.", modifier = Modifier.padding(end = 8.dp))
                        AsyncImage(
                            model = File(path),
                            contentDescription = null,
                            modifier = Modifier.size(56.dp),
                        )
                        Text(
                            text = File(path).name,
                            modifier = Modifier.weight(1f).padding(horizontal = 8.dp),
                            maxLines = 1,
                        )
                        Button(onClick = { Session.moveUp(index) }) { Text("↑") }
                        Button(onClick = { Session.moveDown(index) }) { Text("↓") }
                        Button(onClick = { Session.remove(index) }) { Text("✕") }
                    }
                }
            }

            Spacer(Modifier.height(12.dp))
            Button(
                enabled = Session.inputs.value.isNotEmpty(),
                onClick = { nav.navigate("export") },
            ) {
                Text(tr("Lanjut Ekspor" to "Continue to Export"))
            }
            Button(onClick = { nav.popBackStack() }) {
                Text(tr("Kembali" to "Back"))
            }
        }
    }
}
