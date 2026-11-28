package com.stitch.app.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DragHandle
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.KeyboardArrowUp
import androidx.compose.material.icons.filled.SortByAlpha
import androidx.compose.material.icons.filled.SwapVert
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import coil3.compose.AsyncImage
import com.stitch.app.data.Session
import com.stitch.app.ui.components.SectionLabel
import com.stitch.app.ui.theme.AppShape
import com.stitch.app.ui.theme.Space
import com.stitch.app.ui.tr
import sh.calvin.reorderable.ReorderableCollectionItemScope
import sh.calvin.reorderable.ReorderableItem
import sh.calvin.reorderable.rememberReorderableLazyListState
import java.io.File

/** Page editor with drag reorder and plain, divided rows. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun EditorScreen(nav: NavHostController) {
    val listState = rememberLazyListState()
    val reorderState = rememberReorderableLazyListState(listState) { from, to ->
        Session.move(from.index, to.index)
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(tr("Editor Halaman" to "Page Editor")) },
                navigationIcon = {
                    IconButton(onClick = { nav.popBackStack() }) {
                        Icon(
                            Icons.AutoMirrored.Filled.ArrowBack,
                            contentDescription = tr("Kembali" to "Back"),
                        )
                    }
                },
                actions = {
                    IconButton(onClick = { Session.naturalSort() }) {
                        Icon(
                            Icons.Filled.SortByAlpha,
                            contentDescription = tr("Sort alami" to "Natural sort"),
                        )
                    }
                    IconButton(onClick = { Session.reverse() }) {
                        Icon(
                            Icons.Filled.SwapVert,
                            contentDescription = tr("Balik urutan" to "Reverse order"),
                        )
                    }
                },
            )
        },
    ) { padding ->
        Column(modifier = Modifier.fillMaxSize().padding(padding).padding(horizontal = Space.lg)) {
            Text(
                text = tr("Halaman" to "Pages"),
                style = MaterialTheme.typography.displaySmall,
            )
            Spacer(Modifier.height(Space.sm))
            SectionLabel(tr("Urutan" to "Order"))
            Spacer(Modifier.height(Space.sm))

            if (Session.inputs.value.isEmpty()) {
                Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text(
                            tr("Belum ada halaman" to "No pages yet"),
                            style = MaterialTheme.typography.titleMedium,
                        )
                        Text(
                            tr("Impor gambar dari layar utama." to "Import images from the home screen."),
                            style = MaterialTheme.typography.bodySmall,
                        )
                        Spacer(Modifier.height(Space.lg))
                        Button(onClick = { nav.popBackStack() }) {
                            Text(tr("Kembali" to "Back"))
                        }
                    }
                }
            } else {
                LazyColumn(
                    state = listState,
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(Space.xs),
                ) {
                    itemsIndexed(Session.inputs.value, key = { _, path -> path }) { index, path ->
                        ReorderableItem(reorderState, key = path) { _ ->
                            PageRow(index = index, path = path, scope = this)
                        }
                    }
                }
            }

            Spacer(Modifier.height(Space.md))
            Button(
                modifier = Modifier.fillMaxWidth().height(48.dp),
                enabled = Session.inputs.value.isNotEmpty(),
                onClick = { nav.navigate("export") },
            ) {
                Text(tr("Lanjut Ekspor" to "Continue to Export"))
            }
            Spacer(Modifier.height(Space.lg))
        }
    }
}

@Composable
private fun PageRow(index: Int, path: String, scope: ReorderableCollectionItemScope) {
    Column {
        Row(
            modifier = Modifier.fillMaxWidth().heightIn(min = 80.dp).padding(vertical = Space.sm),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(
                modifier = with(scope) { Modifier.draggableHandle() },
                onClick = {},
            ) {
                Icon(
                    Icons.Filled.DragHandle,
                    contentDescription = tr("Geser urutan" to "Drag to reorder"),
                )
            }
            Text(
                text = "${index + 1}",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.width(Space.xl),
            )
            AsyncImage(
                model = File(path),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier
                    .clip(AppShape.Thumbnail)
                    .height(64.dp)
                    .width(64.dp),
            )
            Spacer(Modifier.width(Space.sm))
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = File(path).name,
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = "${maxOf(1L, File(path).length() / 1024)} KB",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            IconButton(onClick = { Session.moveUp(index) }) {
                Icon(
                    Icons.Filled.KeyboardArrowUp,
                    contentDescription = tr("Naik" to "Move up"),
                )
            }
            IconButton(onClick = { Session.moveDown(index) }) {
                Icon(
                    Icons.Filled.KeyboardArrowDown,
                    contentDescription = tr("Turun" to "Move down"),
                )
            }
            IconButton(onClick = { Session.remove(index) }) {
                Icon(
                    Icons.Filled.Delete,
                    contentDescription = tr("Hapus" to "Remove"),
                )
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
    }
}
