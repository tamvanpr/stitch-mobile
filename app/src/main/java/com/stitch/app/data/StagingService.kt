package com.stitch.app.data

import android.content.Context
import android.net.Uri
import android.util.Log
import androidx.documentfile.provider.DocumentFile
import java.io.File
import java.io.FileOutputStream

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
                    val target = inputsDir.resolve("tree_${staged.size}_${child.name}")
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
        val clean = last.replace(Regex("[^a-zA-Z0-9._-]"), "_")
        return "in_${index}_${clean}"
    }

    private fun isImage(name: String): Boolean {
        val ext = name.substringAfterLast('.', "").lowercase()
        return ext in setOf("jpg", "jpeg", "png", "webp", "bmp")
    }

    /** Result of a staging operation. */
    data class StagingReport(
        val staged: List<File>,
        val skipped: List<String>,
    ) {
        val ok: Boolean get() = staged.isNotEmpty() || skipped.isEmpty()
    }
}
