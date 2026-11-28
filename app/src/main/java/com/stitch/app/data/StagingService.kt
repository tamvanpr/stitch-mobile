package com.stitch.app.data

import android.content.Context
import android.net.Uri
import android.util.Log
import androidx.documentfile.provider.DocumentFile
import java.io.File
import java.io.FileOutputStream
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/**
 * Stages SAF-selected images into the app's cache directory so the Rust
 * engine can work on real file paths (PRD §6.4 step 1).
 *
 * M2: bulk + folder + ZIP. M3: ZIP extraction is wired to `stitch-core`'s
 * zip guard (FR-03).
 */
class StagingService(private val context: Context) {

    val inputsDir: File get() = context.cacheDir.resolve("inputs")

    init {
        inputsDir.mkdirs()
    }

    /**
     * Copy the given URIs into [inputsDir] under `inputs/`, returning the
     * staged file paths in the same order.
     *
     * Corrupt/unreadable files are skipped and reported via [StagingReport].
     */
    fun stageImages(uris: List<Uri>): StagingReport {
        val staged = mutableListOf<File>()
        val skipped = mutableListOf<String>()
        for (uri in uris) {
            try {
                val name = resolveName(uri, staged.size)
                val target = inputsDir.resolve(name)
                val input = context.contentResolver.openInputStream(uri)
                if (input == null) {
                    skipped += "$uri (no stream)"
                    continue
                }
                input.use { stream ->
                    FileOutputStream(target).use { output ->
                        stream.copyTo(output)
                    }
                }
                staged += target
            } catch (e: Exception) {
                skipped += "${uri} (${e.message ?: e::class.simpleName})"
            }
        }
        return StagingReport(staged, skipped)
    }

    /**
     * Recursively walk a SAF tree and stage all image files (M2 FR-02).
     */
    fun stageFolder(uri: Uri, recursive: Boolean = true): StagingReport {
        val root = DocumentFile.fromTreeUri(context, uri) ?: return StagingReport(emptyList(), listOf("$uri (not a tree)"))
        val staged = mutableListOf<File>()
        val skipped = mutableListOf<String>()
        walk(root, 0, staged, skipped, recursive)
        return StagingReport(staged, skipped)
    }

    private fun walk(
        dir: DocumentFile,
        depth: Int,
        staged: MutableList<File>,
        skipped: MutableList<String>,
        recursive: Boolean
    ) {
        if (depth > 64) {
            skipped += "${dir.uri} (depth > 64)"
            return
        }
        dir.listFiles().forEach { child ->
            if (child.isDirectory) {
                if (recursive) walk(child, depth + 1, staged, skipped, recursive)
            } else if (isImage(child.name ?: "")) {
                try {
                    val base = child.name ?: "tree_${staged.size}"
                    val named = if (base.contains('.')) base else "$base.${mimeExt(child.type)}"
                    val target = inputsDir.resolve("tree_${staged.size}_$named")
                    context.contentResolver.openInputStream(child.uri)?.use { input ->
                        FileOutputStream(target).use { input.copyTo(it) }
                    } ?: run {
                        skipped += "${child.uri} (no stream)"
                        return@forEach
                    }
                    staged += target
                } catch (e: Exception) {
                    skipped += "${child.uri} (${e.message})"
                }
            }
        }
    }

    private fun resolveName(uri: Uri, index: Int): String {
        val last = uri.lastPathSegment ?: "image_$index"
        var clean = last.replace(Regex("[^a-zA-Z0-9._-]"), "_")
        if (!clean.contains('.')) {
            clean = "$clean.${mimeExt(context.contentResolver.getType(uri))}"
        }
        return "in_${index}_${clean}"
    }

    /** SAF sometimes hides extensions; fall back to the reported MIME type. */
    private fun mimeExt(mime: String?): String = when {
        mime?.contains("png") == true -> "png"
        mime?.contains("webp") == true -> "webp"
        else -> "jpg"
    }

    private fun isImage(name: String): Boolean {
        val ext = name.substringAfterLast('.', "").lowercase()
        return ext in setOf("jpg", "jpeg", "png", "webp")
    }

    /** Copy a SAF-selected ZIP/CBZ into cache for the native `unzip` job. */
    fun stageArchive(uri: Uri): String? {
        return try {
            val target = inputsDir.resolve("archive_${System.currentTimeMillis()}.zip")
            val input = context.contentResolver.openInputStream(uri) ?: return null
            input.use { src -> FileOutputStream(target).use { src.copyTo(it) } }
            target.absolutePath
        } catch (e: Exception) {
            Log.e(TAG, "stageArchive: ${e.message}")
            null
        }
    }

    /** Copy finished output files into a SAF folder (FR-11). */
    fun exportToFolder(treeUri: Uri, files: List<File>): Int {
        val root = DocumentFile.fromTreeUri(context, treeUri) ?: return 0
        var written = 0
        for (file in files) {
            try {
                val doc = root.createFile("image/*", file.name) ?: continue
                context.contentResolver.openOutputStream(doc.uri)?.use { out ->
                    file.inputStream().use { it.copyTo(out) }
                } ?: continue
                written++
            } catch (e: Exception) {
                Log.e(TAG, "exportToFolder: ${e.message}")
            }
        }
        return written
    }

    /** Write finished output files into one SAF document as a ZIP (FR-11). */
    fun exportToZip(target: Uri, files: List<File>): Int {
        return try {
            val out = context.contentResolver.openOutputStream(target) ?: return 0
            var written = 0
            ZipOutputStream(out).use { zip ->
                for (file in files) {
                    zip.putNextEntry(ZipEntry(file.name))
                    file.inputStream().use { it.copyTo(zip) }
                    zip.closeEntry()
                    written++
                }
            }
            written
        } catch (e: Exception) {
            Log.e(TAG, "exportToZip: ${e.message}")
            0
        }
    }

    companion object {
        private const val TAG = "StagingService"
    }

    /** Result of a staging operation. */
    data class StagingReport(
        val staged: List<File>,
        val skipped: List<String>,
    ) {
        val ok: Boolean get() = staged.isNotEmpty() || skipped.isEmpty()
    }
}
