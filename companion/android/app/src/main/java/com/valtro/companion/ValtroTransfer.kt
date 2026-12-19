package com.valtro.companion

import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.documentfile.provider.DocumentFile
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.security.MessageDigest

object ValtroTransfer {
    @Volatile private var running = false
    @Volatile private var serverSock: ServerSocket? = null

    fun startServer(ctx: Context, port: Int, onActivity: (String) -> Unit) {
        if (running) return
        running = true
        Thread {
            runCatching {
                ServerSocket().use { ss ->
                    ss.reuseAddress = true
                    ss.bind(InetSocketAddress(port))
                    ss.soTimeout = 1500
                    serverSock = ss
                    while (running) {
                        val sock = runCatching { ss.accept() }.getOrNull() ?: continue
                        Thread { handleClient(ctx, sock, onActivity) }.start()
                    }
                }
            }.onFailure { Log.w("ValtroXfer", "file server stopped", it) }
            serverSock = null
            running = false
        }.start()
    }

    fun stopServer() {
        running = false
        runCatching { serverSock?.close() }
    }

    private fun handleClient(ctx: Context, sock: Socket, onActivity: (String) -> Unit) {
        sock.use { s ->
            runCatching {
                s.soTimeout = 30_000
                val inp = BufferedInputStream(s.getInputStream())
                val line = readHeaderLine(inp) ?: return
                val hdr = JSONObject(line)
                val mode = hdr.optString("mode")
                val name = hdr.optString("name", "file.bin")
                val size = hdr.optLong("size", -1L)
                val token = hdr.optString("token")
                val inv = ValtroLinkService.savedInvite(ctx) ?: return
                val expected = ValtroProtocol.transferToken(inv.secret, mode, name, size)
                val tokBytes = ValtroCrypto.hexDecode(token) ?: return
                val expBytes = ValtroCrypto.hexDecode(expected) ?: return
                if (!MessageDigest.isEqual(tokBytes, expBytes)) return

                when (mode) {
                    "push" -> receiveFromPc(ctx, inp, s.getOutputStream(), name, size, hdr.optString("sha256_hex"), hdr.optBoolean("auto_open", false), onActivity)
                    "pull" -> serveSharedFile(ctx, hdr.optString("remote_id"), name, size, s.getOutputStream(), onActivity)
                }
            }.onFailure { Log.w("ValtroXfer", "client error", it) }
        }
    }

    private fun receiveFromPc(
        ctx: Context,
        inp: InputStream,
        out: OutputStream,
        rawName: String,
        size: Long,
        expectedSha: String,
        autoOpen: Boolean,
        onActivity: (String) -> Unit,
    ) {
        if (size < 0 || size > 512L * 1024L * 1024L) return
        val safeName = rawName.substringAfterLast('/').substringAfterLast('\\').ifBlank { "file.bin" }
        val (sink, savedUri) = openDownloadSink(ctx, safeName) ?: return
        val digest = MessageDigest.getInstance("SHA-256")
        val ok = streamWithProgress(safeName, size, sending = false, digest, inp, sink)
        if (!ok) return
        val actualSha = ValtroCrypto.hexEncode(digest.digest())
        if (expectedSha.isNotBlank() && !expectedSha.equals(actualSha, ignoreCase = true)) return
        finalizeDownload(ctx, savedUri)
        out.write("OK\n".toByteArray())
        out.flush()
        postFileNotification(ctx, safeName, savedUri, autoOpen)
        onActivity("Received $safeName from PC")
    }

    private fun findInTree(root: DocumentFile, targetUri: String, depth: Int = 0): DocumentFile? {
        if (depth > 5) return null
        val files = root.listFiles()
        for (f in files) {
            if (f.uri.toString() == targetUri) return f
        }
        for (f in files) {
            if (f.isDirectory) {
                val found = findInTree(f, targetUri, depth + 1)
                if (found != null) return found
            }
        }
        return null
    }

    private fun serveSharedFile(ctx: Context, remoteId: String, name: String, size: Long, out: OutputStream, onActivity: (String) -> Unit) {
        val treeStr = ctx.getSharedPreferences("valtro_companion", Context.MODE_PRIVATE).getString("shared_tree_uri", null) ?: return
        val tree = DocumentFile.fromTreeUri(ctx, Uri.parse(treeStr)) ?: return
        val target = findInTree(tree, remoteId)?.takeIf { !it.isDirectory } ?: return
        ctx.contentResolver.openInputStream(target.uri)?.use { inp ->
            if (streamWithProgress(name, size, sending = true, digest = null, inp, out)) {
                out.flush()
                onActivity("PC pulled $name")
            }
        }
    }

    fun sendUriToPc(ctx: Context, ip: String, filePort: Int, devId: String, secret: ByteArray, uri: Uri): String? {
        val (name, size) = queryMeta(ctx, uri)
        if (size <= 0L) return null
        val token = ValtroProtocol.transferToken(secret, "push", name, size)
        val hdr = JSONObject()
            .put("mode", "push")
            .put("device_id", devId)
            .put("name", name)
            .put("size", size)
            .put("token", token)
            .put("auto_open", false)
            .toString() + "\n"
        return runCatching {
            Socket().use { sock ->
                sock.connect(InetSocketAddress(ip, filePort), 5000)
                val out = sock.getOutputStream()
                out.write(hdr.toByteArray(Charsets.UTF_8))
                ctx.contentResolver.openInputStream(uri)?.use { inp ->
                    streamWithProgress(name, size, sending = true, digest = null, inp, out)
                }
                out.flush()
                val resp = BufferedInputStream(sock.getInputStream()).bufferedReader().readLine()
                if (resp == "OK") name else null
            }
        }.getOrNull()
    }

    private fun streamWithProgress(
        name: String,
        size: Long,
        sending: Boolean,
        digest: MessageDigest?,
        inp: InputStream,
        out: OutputStream,
    ): Boolean {
        return try {
            out.let { dest ->
                val buf = ByteArray(64 * 1024)
                var rem = size
                var done = 0L
                var lastEmit = 0L
                ValtroLinkService.updateTransfer(TransferProgress(name, 0L, size, sending))
                while (rem > 0L) {
                    val n = inp.read(buf, 0, minOf(rem, buf.size.toLong()).toInt())
                    if (n <= 0) break
                    dest.write(buf, 0, n)
                    digest?.update(buf, 0, n)
                    rem -= n
                    done += n
                    val now = System.currentTimeMillis()
                    if (rem == 0L || now - lastEmit >= 50) {
                        lastEmit = now
                        ValtroLinkService.updateTransfer(TransferProgress(name, done, size, sending))
                    }
                }
                dest.flush()
                done == size
            }
        } finally {
            ValtroLinkService.updateTransfer(null)
        }
    }

    fun browseSharedFolder(ctx: Context, scope: String = "recent", folderId: String? = null): Pair<String, List<JSONObject>> {
        val treeStr = ctx.getSharedPreferences("valtro_companion", Context.MODE_PRIVATE).getString("shared_tree_uri", null)
            ?: return "Shared" to emptyList()
        val tree = runCatching { DocumentFile.fromTreeUri(ctx, Uri.parse(treeStr)) }.getOrNull()
            ?: return "Shared" to emptyList()
        val current = folderId?.takeIf { it.isNotBlank() }?.let { findInTree(tree, it)?.takeIf { d -> d.isDirectory } } ?: tree
        val label = current.name ?: "Shared"
        val items = current.listFiles().asSequence()
            .filter { it.name != null }
            .filter { f ->
                if (f.isDirectory) return@filter true
                val mime = f.type.orEmpty()
                val name = f.name.orEmpty().lowercase()
                when (scope) {
                    "photos" -> mime.startsWith("image/") || mime.startsWith("video/") || name.endsWith(".jpg") || name.endsWith(".png") || name.endsWith(".webp")
                    "documents" -> mime.startsWith("application/") || mime.startsWith("text/") || name.endsWith(".pdf") || name.endsWith(".docx") || name.endsWith(".txt")
                    else -> true
                }
            }
            .sortedWith(compareByDescending<DocumentFile> { it.isDirectory }.thenByDescending { if (it.isDirectory) 0L else it.lastModified() }.thenBy { it.name.orEmpty().lowercase() })
            .take(60)
            .map { f ->
                JSONObject()
                    .put("id", f.uri.toString())
                    .put("name", f.name!!)
                    .put("size", if (f.isDirectory) 0L else f.length())
                    .put("is_dir", f.isDirectory)
                    .put("mime", if (f.isDirectory) "inode/directory" else f.type ?: "application/octet-stream")
                    .put("modified_ms", f.lastModified())
            }.toList()
        return label to items
    }

    private fun readHeaderLine(inp: InputStream): String? {
        val buf = ByteArrayOutputStream()
        while (buf.size() < 16384) {
            val b = inp.read()
            if (b < 0 || b == '\n'.code) break
            buf.write(b)
        }
        return buf.toString(Charsets.UTF_8.name()).trim().takeIf { it.isNotEmpty() }
    }

    private fun openDownloadSink(ctx: Context, name: String): Pair<OutputStream, Uri?>? {
        val ext = name.substringAfterLast('.', "").lowercase()
        val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
        if (Build.VERSION.SDK_INT >= 29) {
            val cv = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, name)
                put(MediaStore.Downloads.MIME_TYPE, mime)
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/Valtro")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            val uri = ctx.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, cv) ?: return null
            val os = ctx.contentResolver.openOutputStream(uri) ?: return null
            return os to uri
        }
        val dir = File(ctx.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), "Valtro").apply { mkdirs() }
        val file = File(dir, name)
        return FileOutputStream(file) to Uri.fromFile(file)
    }

    private fun finalizeDownload(ctx: Context, uri: Uri?) {
        if (uri != null && Build.VERSION.SDK_INT >= 29 && uri.scheme == "content") {
            val cv = ContentValues().apply { put(MediaStore.Downloads.IS_PENDING, 0) }
            runCatching { ctx.contentResolver.update(uri, cv, null, null) }
        }
    }

    private fun postFileNotification(ctx: Context, name: String, uri: Uri?, autoOpen: Boolean) {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        val intent = if (uri != null && uri.scheme == "content") {
            Intent(Intent.ACTION_VIEW).setDataAndType(uri, ctx.contentResolver.getType(uri) ?: "*/*")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        } else {
            Intent(ctx, MainActivity::class.java)
        }
        val pi = PendingIntent.getActivity(ctx, 102, intent, PendingIntent.FLAG_IMMUTABLE)
        val n = android.app.Notification.Builder(ctx, "valtro_link")
            .setContentTitle(if (autoOpen) "Received: $name (Tap to open)" else "Saved from PC: $name")
            .setContentText("Saved in Downloads/Valtro")
            .setSmallIcon(android.R.drawable.stat_sys_download_done)
            .setContentIntent(pi)
            .setAutoCancel(true)
            .build()
        nm.notify(44, n)
    }

    private fun queryMeta(ctx: Context, uri: Uri): Pair<String, Long> {
        var name = "file.bin"
        var size = 0L
        ctx.contentResolver.query(uri, null, null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                val ni = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                val si = c.getColumnIndex(OpenableColumns.SIZE)
                if (ni >= 0) name = c.getString(ni) ?: name
                if (si >= 0) size = c.getLong(si)
            }
        }
        return name to size
    }
}
