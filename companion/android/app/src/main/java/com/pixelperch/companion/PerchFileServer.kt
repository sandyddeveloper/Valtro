package com.pixelperch.companion

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.BufferedReader
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.InputStreamReader
import java.net.ServerSocket
import java.net.Socket
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.util.concurrent.Executors

object PerchFileServer {
    private val pool = Executors.newCachedThreadPool()
    private var server: ServerSocket? = null
    @Volatile var localPort: Int = 41822

    fun start(ctx: Context, deviceIdProvider: () -> String, secretProvider: () -> ByteArray?) {
        if (server != null) return
        val ss = runCatching { ServerSocket(41822) }.getOrElse { ServerSocket(0) }
        localPort = ss.localPort
        server = ss
        pool.execute {
            while (!ss.isClosed) {
                runCatching {
                    val sock = ss.accept()
                    pool.execute { handleClient(ctx.applicationContext, sock, deviceIdProvider, secretProvider) }
                }
            }
        }
    }

    fun stop() {
        runCatching { server?.close() }
        server = null
    }

    fun sendUriToPc(ctx: Context, ip: String, filePort: Int, deviceId: String, secret: ByteArray, uri: Uri): Boolean {
        val resolver = ctx.contentResolver
        val (name, size) = queryNameAndSize(resolver, uri) ?: return false
        val bytes = resolver.openInputStream(uri)?.use { it.readBytes() } ?: return false
        val sha = PerchCrypto.sha256Hex(bytes)
        val hdr = JSONObject()
            .put("mode", "push")
            .put("device_id", deviceId)
            .put("remote_id", "")
            .put("name", name)
            .put("size", bytes.size.toLong().coerceAtLeast(size))
            .put("sha256_hex", sha)
            .put("token", PerchCrypto.transferToken(secret, "push", name, bytes.size.toLong()))
            .put("auto_open", false)
        return Socket(ip, filePort).use { sock ->
            sock.soTimeout = 30_000
            val out = sock.getOutputStream()
            out.write((hdr.toString() + "\n").toByteArray(StandardCharsets.UTF_8))
            out.write(bytes)
            out.flush()
            val ack = BufferedReader(InputStreamReader(sock.getInputStream())).readLine()
            ack == "OK"
        }
    }

    fun browse(ctx: Context, scope: String): List<JSONObject> {
        val out = mutableListOf<JSONObject>()
        when (scope) {
            "photos" -> {
                val proj = arrayOf(MediaStore.Images.Media._ID, MediaStore.Images.Media.DISPLAY_NAME, MediaStore.Images.Media.SIZE, MediaStore.Images.Media.DATE_MODIFIED)
                ctx.contentResolver.query(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, proj, null, null, "${MediaStore.Images.Media.DATE_MODIFIED} DESC")?.use { c ->
                    while (c.moveToNext() && out.size < 40) {
                        val id = Uri.withAppendedPath(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, c.getLong(0).toString()).toString()
                        out += JSONObject().put("id", id).put("name", c.getString(1) ?: "image.jpg").put("size", c.getLong(2)).put("is_dir", false).put("mime", "image/*").put("modified_ms", c.getLong(3) * 1000)
                    }
                }
            }
            else -> {
                val dir = Environment.getExternalStoragePublicDirectory(if (scope == "documents") Environment.DIRECTORY_DOCUMENTS else Environment.DIRECTORY_DOWNLOADS)
                dir?.listFiles()?.filter { it.isFile }?.sortedByDescending { it.lastModified() }?.take(40)?.forEach { f ->
                    out += JSONObject().put("id", f.absolutePath).put("name", f.name).put("size", f.length()).put("is_dir", false).put("mime", mimeOf(f.name)).put("modified_ms", f.lastModified())
                }
            }
        }
        return out
    }

    private fun handleClient(ctx: Context, sock: Socket, deviceIdProvider: () -> String, secretProvider: () -> ByteArray?) {
        sock.use { s ->
            s.soTimeout = 30_000
            val inp = BufferedInputStream(s.getInputStream())
            val line = readLine(inp) ?: return
            val hdr = JSONObject(line)
            val mode = hdr.optString("mode")
            val name = hdr.optString("name", "file.bin").replace(Regex("[\\\\/:*?\"<>|]"), "_")
            val size = hdr.optLong("size", -1L)
            val token = hdr.optString("token")
            val secret = secretProvider() ?: return
            if (hdr.optString("device_id") != deviceIdProvider()) return
            val expected = PerchCrypto.transferToken(secret, mode, name, size)
            if (!MessageDigest.isEqual(token.toByteArray(), expected.toByteArray())) return

            if (mode == "push" && size >= 0) {
                val folder = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "PixelPerch").apply { mkdirs() }
                val dest = File(folder, name)
                FileOutputStream(dest).use { out ->
                    val buf = ByteArray(64 * 1024)
                    var left = size
                    while (left > 0) {
                        val n = inp.read(buf, 0, minOf(buf.size.toLong(), left).toInt())
                        if (n <= 0) break
                        out.write(buf, 0, n)
                        left -= n
                    }
                }
                s.getOutputStream().write("OK\n".toByteArray())
                if (hdr.optBoolean("auto_open", false)) {
                    openOnAndroid(ctx, dest)
                }
            } else if (mode == "pull") {
                val rid = hdr.optString("remote_id")
                val bytes = if (rid.startsWith("content://")) {
                    ctx.contentResolver.openInputStream(Uri.parse(rid))?.use { it.readBytes() } ?: ByteArray(0)
                } else {
                    File(rid).takeIf { it.isFile && it.canRead() }?.let { FileInputStream(it).use { f -> f.readBytes() } } ?: ByteArray(0)
                }
                s.getOutputStream().write(bytes)
                s.getOutputStream().flush()
            }
        }
    }

    private fun openOnAndroid(ctx: Context, file: File) {
        val uri = FileProvider.getUriForFile(ctx, "${ctx.packageName}.fileprovider", file)
        val intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, mimeOf(file.name))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        runCatching { ctx.startActivity(intent) }
    }

    private fun queryNameAndSize(resolver: ContentResolver, uri: Uri): Pair<String, Long>? {
        resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
            if (c.moveToFirst()) return (c.getString(0) ?: "shared_file") to c.getLong(1)
        }
        return (uri.lastPathSegment ?: "shared_file") to 0L
    }

    private fun readLine(inp: BufferedInputStream): String? {
        val bytes = mutableListOf<Byte>()
        while (bytes.size < 8192) {
            val b = inp.read()
            if (b < 0 || b == '\n'.code) break
            bytes += b.toByte()
        }
        return if (bytes.isEmpty()) null else String(bytes.toByteArray(), StandardCharsets.UTF_8)
    }

    private fun mimeOf(name: String): String =
        MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()) ?: "*/*"
}
