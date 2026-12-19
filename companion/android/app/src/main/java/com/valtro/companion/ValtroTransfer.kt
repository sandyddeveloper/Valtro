package com.valtro.companion

import android.content.Context
import android.net.Uri
import android.provider.OpenableColumns
import androidx.documentfile.provider.DocumentFile
import org.json.JSONObject
import java.io.BufferedInputStream
import java.net.InetSocketAddress
import java.net.Socket

object ValtroTransfer {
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
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = inp.read(buf)
                        if (n <= 0) break
                        out.write(buf, 0, n)
                    }
                }
                out.flush()
                val resp = BufferedInputStream(sock.getInputStream()).bufferedReader().readLine()
                if (resp == "OK") name else null
            }
        }.getOrNull()
    }

    fun browseSharedFolder(ctx: Context): List<JSONObject> {
        val treeStr = ctx.getSharedPreferences("valtro_companion", Context.MODE_PRIVATE).getString("shared_tree_uri", null) ?: return emptyList()
        val tree = runCatching { DocumentFile.fromTreeUri(ctx, Uri.parse(treeStr)) }.getOrNull() ?: return emptyList()
        return tree.listFiles().take(40).mapNotNull { f ->
            val name = f.name ?: return@mapNotNull null
            JSONObject()
                .put("id", f.uri.toString())
                .put("name", name)
                .put("size", f.length())
                .put("is_dir", f.isDirectory)
                .put("mime", f.type ?: "application/octet-stream")
                .put("modified_ms", f.lastModified())
        }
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
