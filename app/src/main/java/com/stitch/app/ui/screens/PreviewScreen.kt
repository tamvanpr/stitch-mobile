package com.stitch.app.ui.screens

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.IntSize
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.navigation.NavHostController
import com.stitch.app.core.NativeBridge
import com.stitch.app.data.Session
import com.stitch.app.ui.tr
import kotlinx.coroutines.launch
import org.json.JSONObject
import kotlin.math.abs

/** Interactive strip overview with automatic + manual cut lines (FR-08/09/12). */
@Composable
fun PreviewScreen(nav: NavHostController) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val selected = remember { mutableStateOf(-1) }
    val stripPath = Session.stripPath.value
    val overview = remember(stripPath) { decodeOverview(stripPath, 1000) }
    val imageBitmap = remember(overview) { overview?.first?.asImageBitmap() }
    val fullHeight = overview?.second ?: 1
    val maxH = Session.settings.value.maxSliceH

    fun analyze() {
        if (stripPath.isBlank() || !NativeBridge.isLoaded()) {
            Session.message.value = "Strip belum tersedia / no strip available"
            return
        }
        val params = JSONObject()
            .put("strip", stripPath)
            .put("max_h", maxH)
            .put("sensitivity", Session.settings.value.sensitivity)
        val id = NativeBridge.startJob(NativeBridge.JobKind.ANALYZE, params)
        Session.message.value = "Menganalisis… / analyzing…"
        scope.launch {
            val status = Session.awaitJob(id) { Session.jobStatus.value = it }
            if (status.state == "done") {
                val arr = JSONObject(status.result ?: "{}").optJSONArray("cuts")
                    ?: org.json.JSONArray()
                val ys = mutableListOf<Int>()
                val risks = mutableListOf<Boolean>()
                for (i in 0 until arr.length()) {
                    val cut = arr.optJSONObject(i) ?: continue
                    ys += cut.optInt("y")
                    risks += cut.optBoolean("risk_high")
                }
                Session.cuts.value = ys.sorted()
                Session.cutRisks.value = risks
                Session.message.value = "Ditemukan ${ys.size} potongan / cuts found"
            } else {
                Session.message.value = "Analisis gagal / failed: ${status.error ?: status.state}"
            }
        }
    }

    Scaffold { padding ->
        Column(modifier = Modifier.fillMaxSize().padding(padding).padding(16.dp)) {
            Text(tr("Preview & Potongan" to "Preview & Cuts"), style = MaterialTheme.typography.headlineMedium)
            Text(
                tr("Geser garis untuk mengatur potongan" to "Drag a line to adjust a cut"),
                style = MaterialTheme.typography.bodyMedium,
            )

            Canvas(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(420.dp)
                    .pointerInput(Unit) {
                        detectDragGestures(
                            onDragStart = { offset ->
                                val scale = fullHeight.toFloat() / size.height
                                val y = offset.y * scale
                                var best = -1
                                var bestDist = Float.MAX_VALUE
                                Session.cuts.value.forEachIndexed { i, cutY ->
                                    val d = abs(cutY - y)
                                    if (d < bestDist) {
                                        bestDist = d
                                        best = i
                                    }
                                }
                                selected.value = if (bestDist <= 40f * scale) best else -1
                            },
                            onDrag = { change, drag ->
                                val idx = selected.value
                                if (idx >= 0) {
                                    val scale = fullHeight.toFloat() / size.height
                                    val current = Session.cuts.value.getOrNull(idx) ?: 0
                                    Session.adjustCut(idx, (current + drag.y * scale).toInt())
                                }
                            },
                        )
                    }
            ) {
                val bmp = imageBitmap
                if (bmp != null) {
                    val scale = size.width / bmp.width
                    drawImage(
                        bmp,
                        dstSize = IntSize(
                            (bmp.width * scale).toInt(),
                            (bmp.height * scale).toInt(),
                        ),
                    )
                }
                for ((i, y) in Session.cuts.value.withIndex()) {
                    val py = y * size.height / fullHeight
                    val color = if (Session.cutRisks.value.getOrNull(i) == true) Color.Red else Color.Green
                    drawLine(color, Offset(0f, py), Offset(size.width, py), strokeWidth = 3f)
                }
            }

            Spacer(Modifier.height(12.dp))
            Text(Session.message.value, style = MaterialTheme.typography.bodySmall)
            Row {
                Button(onClick = { analyze() }) {
                    Text(tr("Analisis otomatis" to "Auto analyze"))
                }
                Button(onClick = {
                    val list = Session.cuts.value.toMutableList()
                    if (list.isEmpty()) list.add(maxH.coerceAtMost(fullHeight - 1))
                    else list.add((list.last() + maxH).coerceAtMost(fullHeight - 1))
                    Session.cuts.value = list.sorted()
                }) {
                    Text(tr("Tambah" to "Add"))
                }
                Button(onClick = {
                    val idx = selected.value
                    if (idx in Session.cuts.value.indices) {
                        Session.cuts.value = Session.cuts.value.filterIndexed { i, _ -> i != idx }
                        selected.value = -1
                    }
                }) {
                    Text(tr("Hapus" to "Remove"))
                }
                Button(onClick = {
                    val idx = selected.value
                    if (idx in Session.cuts.value.indices) Session.toggleLock(idx)
                }) {
                    Text(tr("Kunci" to "Lock"))
                }
            }
            Button(onClick = { nav.navigate("export") }) {
                Text(tr("Pakai potongan ini" to "Use these cuts"))
            }
            Button(onClick = { nav.popBackStack() }) {
                Text(tr("Kembali" to "Back"))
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
