package com.stitch.app.ui.screens

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Analytics
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.LockOpen
import androidx.compose.material.icons.filled.ZoomIn
import androidx.compose.material.icons.filled.ZoomOut
import androidx.compose.material3.AssistChip
import androidx.compose.material3.AssistChipDefaults
import androidx.compose.material3.Button
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import com.stitch.app.core.NativeBridge
import com.stitch.app.data.Session
import com.stitch.app.ui.components.SectionLabel
import com.stitch.app.ui.theme.AppShape
import com.stitch.app.ui.theme.Space
import com.stitch.app.ui.tr
import kotlinx.coroutines.launch
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.roundToInt

/** Interactive strip preview: auto-safe-cut, draggable numbered cuts, zoom (FR-08/09/12). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PreviewScreen(nav: NavHostController) {
    val scope = rememberCoroutineScope()
    val selected = remember { mutableStateOf(-1) }
    val zoom = remember { mutableStateOf(1f) }
    val stripPath = Session.stripPath.value
    val overview = remember(stripPath) { decodeOverview(stripPath, 1000) }
    val imageBitmap = remember(overview) { overview?.first?.asImageBitmap() }
    val fullHeight = overview?.second ?: 1
    val maxH = Session.settings.value.maxSliceH
    val canvasHeight = 360.dp * zoom.value

    fun analyze() {
        if (stripPath.isBlank() || !NativeBridge.isLoaded()) {
            Session.message.value = "Strip belum tersedia"
            return
        }
        val params = JSONObject()
            .put("strip", stripPath)
            .put("max_h", maxH)
            .put("sensitivity", Session.settings.value.sensitivity)
        val id = NativeBridge.startJob(NativeBridge.JobKind.ANALYZE, params)
        Session.message.value = tr("Menganalisis..." to "Analyzing...")
        scope.launch {
            val status = Session.awaitJob(id) { Session.jobStatus.value = it }
            if (status.state == "done") {
                val arr = JSONObject(status.result ?: "{}").optJSONArray("cuts")
                    ?: org.json.JSONArray()
                val pairs = mutableListOf<Pair<Int, Boolean>>()
                for (i in 0 until arr.length()) {
                    val cut = arr.optJSONObject(i) ?: continue
                    pairs += cut.optInt("y") to cut.optBoolean("risk_high")
                }
                val sorted = pairs.sortedBy { it.first }
                Session.cuts.value = sorted.map { it.first }
                Session.cutRisks.value = sorted.map { it.second }
                Session.message.value = "Ditemukan ${sorted.size} potongan"
            } else {
                Session.message.value = "Analisis gagal: ${status.error ?: status.state}"
            }
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(tr("Preview & Potongan" to "Preview & Cuts")) },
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
            val risks = Session.cutRisks.value
            val fallbackColor = MaterialTheme.colorScheme.primary
            val cutColors = risks.indices.map { i ->
                if (risks[i]) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary
            }
            Text(
                tr("Preview" to "Preview"),
                style = MaterialTheme.typography.displaySmall,
            )
            Spacer(Modifier.height(Space.sm))
            SectionLabel(tr("Potongan" to "Cuts"))
            Spacer(Modifier.height(Space.sm))
            Text(
                text = "${Session.cuts.value.size} " + tr("potongan" to "cuts") +
                    " | " + tr("maks" to "max") + " $maxH px",
                style = MaterialTheme.typography.titleSmall,
            )
            Spacer(Modifier.height(8.dp))

            Column(modifier = Modifier.weight(1f).verticalScroll(rememberScrollState())) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(canvasHeight)
                        .pointerInput(Unit) {
                            detectTransformGestures { _, _, change, _ ->
                                zoom.value = (zoom.value * change).coerceIn(1f, 4f)
                            }
                        }
                        .pointerInput(Unit) {
                            detectDragGestures(
                                onDragStart = { position ->
                                    val scale = fullHeight.toFloat() / size.height
                                    val y = position.y * scale
                                    var nearest = -1
                                    var distance = Float.MAX_VALUE
                                    Session.cuts.value.forEachIndexed { i, cut ->
                                        val d = abs(cut - y)
                                        if (d < distance) {
                                            distance = d
                                            nearest = i
                                        }
                                    }
                                    selected.value = if (distance <= 40f * scale) nearest else -1
                                },
                                onDrag = { _, drag ->
                                    val idx = selected.value
                                    if (idx >= 0) {
                                        val scale = fullHeight.toFloat() / size.height
                                        val current = Session.cuts.value.getOrNull(idx) ?: 0
                                        Session.adjustCut(idx, (current + drag.y * scale).toInt())
                                    }
                                },
                            )
                        },
                ) {
                    Canvas(modifier = Modifier.matchParentSize()) {
                        val bmp = imageBitmap
                        if (bmp != null) {
                            val scale = size.width / bmp.width
                            drawImage(
                                bmp,
                                dstSize = IntSize(
                                    (bmp.width * scale).roundToInt(),
                                    (bmp.height * scale).roundToInt(),
                                ),
                            )
                        }
                        for ((i, y) in Session.cuts.value.withIndex()) {
                            val py = y * size.height / fullHeight
                            drawLine(
                                color = cutColors.getOrNull(i) ?: fallbackColor,
                                start = Offset(0f, py),
                                end = Offset(size.width, py),
                                strokeWidth = if (selected.value == i) 5f else 2f,
                            )
                        }
                    }
                    Session.cuts.value.forEachIndexed { i, y ->
                        val yDp = (y.toFloat() / fullHeight) * canvasHeight.value
                        val risky = risks.getOrNull(i) == true
                        AssistChip(
                            onClick = { selected.value = i },
                            shape = AppShape.Chip,
                            colors = AssistChipDefaults.assistChipColors(
                                containerColor = if (risky) {
                                    MaterialTheme.colorScheme.errorContainer
                                } else {
                                    MaterialTheme.colorScheme.primaryContainer
                                },
                            ),
                            label = {
                                Text(
                                    "${i + 1}${if (risky) " " + tr("Risiko" to "Risk") else ""}",
                                    style = MaterialTheme.typography.labelSmall,
                                )
                            },
                            modifier = Modifier.offset(x = 8.dp, y = yDp.dp),
                        )
                    }
                }
                Spacer(Modifier.height(16.dp))
            }

            Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = { zoom.value = (zoom.value - 0.5f).coerceIn(1f, 4f) }) {
                    Icon(Icons.Filled.ZoomOut, contentDescription = tr("Perkecil" to "Zoom out"))
                }
                Text("${zoom.value.roundToInt()}x", style = MaterialTheme.typography.labelLarge)
                IconButton(onClick = { zoom.value = (zoom.value + 0.5f).coerceIn(1f, 4f) }) {
                    Icon(Icons.Filled.ZoomIn, contentDescription = tr("Perbesar" to "Zoom in"))
                }
            }
            Row(modifier = Modifier.fillMaxWidth()) {
                Button(
                    modifier = Modifier.weight(1f).padding(end = 4.dp).height(48.dp),
                    onClick = { analyze() },
                ) {
                    Icon(Icons.Filled.Analytics, contentDescription = null)
                    Spacer(Modifier.size(4.dp))
                    Text(tr("Analisis" to "Analyze"))
                }
                Button(
                    modifier = Modifier.weight(1f).padding(end = 4.dp).height(48.dp),
                    onClick = {
                        val list = Session.cuts.value.toMutableList()
                        list.add((list.lastOrNull() ?: 0) + maxH.coerceAtMost(fullHeight - 1))
                        Session.cuts.value = list.sorted()
                    },
                ) {
                    Text(tr("Tambah" to "Add"))
                }
                Button(
                    modifier = Modifier.weight(1f).padding(end = 4.dp).height(48.dp),
                    onClick = {
                        val idx = selected.value
                        if (idx in Session.cuts.value.indices) {
                            Session.cuts.value = Session.cuts.value.filterIndexed { i, _ -> i != idx }
                            selected.value = -1
                        }
                    },
                ) {
                    Icon(Icons.Filled.Delete, contentDescription = null)
                    Spacer(Modifier.size(4.dp))
                    Text(tr("Hapus" to "Remove"))
                }
                Button(
                    modifier = Modifier.weight(1f).height(48.dp),
                    onClick = {
                        val idx = selected.value
                        if (idx in Session.cuts.value.indices) Session.toggleLock(idx)
                    },
                ) {
                    val locked = selected.value in Session.lockedCuts.value
                    Icon(
                        if (locked) Icons.Filled.Lock else Icons.Filled.LockOpen,
                        contentDescription = null,
                    )
                    Spacer(Modifier.size(4.dp))
                    Text(tr("Kunci" to "Lock"))
                }
            }
            Button(
                modifier = Modifier.fillMaxWidth().height(48.dp).padding(vertical = 4.dp),
                onClick = { nav.navigate("export") },
            ) {
                Text(tr("Pakai potongan ini" to "Use these cuts"))
            }
        }
    }
}

private fun decodeOverview(path: String, maxWidth: Int): Pair<Bitmap, Int>? {
    if (path.isBlank()) return null
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, bounds)
    val (w, h) = bounds.outWidth to bounds.outHeight
    if (w <= 0 || h <= 0) return null
    var sample = 1
    while (w / sample > maxWidth) sample *= 2
    val bitmap = BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
        ?: return null
    return bitmap to h
}
