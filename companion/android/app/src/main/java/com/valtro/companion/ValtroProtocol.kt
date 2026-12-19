package com.valtro.companion

import android.net.Uri
import org.json.JSONArray
import org.json.JSONObject
import java.io.DataInputStream
import java.io.DataOutputStream

data class PairInvite(
    val ip: String,
    val ctrlPort: Int,
    val filePort: Int,
    val pcId: String,
    val pcName: String,
    val secret: ByteArray,
) {
    companion object {
        fun parse(raw: String): PairInvite? {
            val u = runCatching { Uri.parse(raw.trim()) }.getOrNull() ?: return null
            if (u.scheme != "perch" || u.host != "pair") return null
            val ip = u.getQueryParameter("ip")?.takeIf { it.isNotBlank() } ?: return null
            val p = u.getQueryParameter("p")?.toIntOrNull() ?: 41821
            val fp = u.getQueryParameter("fp")?.toIntOrNull() ?: 41822
            val id = u.getQueryParameter("id")?.takeIf { it.isNotBlank() } ?: return null
            val name = u.getQueryParameter("n")?.ifBlank { "Valtro PC" } ?: "Valtro PC"
            val secret = u.getQueryParameter("s")?.let { ValtroCrypto.hexDecode(it) }?.takeIf { it.size == 32 } ?: return null
            return PairInvite(ip, p, fp, id, name, secret)
        }
    }
}

data class DiscoveredPc(
    val pcId: String,
    val pcName: String,
    val ip: String,
    val ctrlPort: Int,
    val filePort: Int,
    val pairingOpen: Boolean,
)

object ValtroProtocol {
    const val FRAME_HANDSHAKE: Byte = 0x00
    const val FRAME_ENCRYPTED: Byte = 0x01

    fun writeFrame(out: DataOutputStream, type: Byte, payload: ByteArray) {
        out.writeByte(type.toInt())
        out.writeInt(payload.size)
        out.write(payload)
        out.flush()
    }

    fun readFrame(inp: DataInputStream): Pair<Byte, ByteArray> {
        val type = inp.readByte()
        val len = inp.readInt()
        require(len in 1..(16 * 1024 * 1024)) { "invalid frame size: $len" }
        val buf = ByteArray(len)
        inp.readFully(buf)
        return type to buf
    }

    private fun capsJson(): JSONObject = JSONObject()
        .put("notifications", false)
        .put("inline_reply", false)
        .put("file_share", true)
        .put("file_browse", true)
        .put("call_ctrl", false)
        .put("media_ctrl", true)
        .put("screen_mirror", false)

    fun pairRequestJson(devId: String, devName: String, secret: ByteArray): ByteArray {
        val proof = ValtroCrypto.hexEncode(ValtroCrypto.hmacSha256(secret, "PAIR:$devId".toByteArray()))
        return JSONObject()
            .put("type", "pair_request")
            .put("device_id", devId)
            .put("device_name", devName)
            .put("os", "android")
            .put("caps", capsJson())
            .put("file_port", 41822)
            .put("proof_hex", proof)
            .toString().toByteArray(Charsets.UTF_8)
    }

    fun helloJson(devId: String, devName: String, secret: ByteArray): ByteArray {
        val nonce = ValtroCrypto.hexEncode(ValtroCrypto.randomBytes(16))
        val proof = ValtroCrypto.hexEncode(ValtroCrypto.hmacSha256(secret, "HELLO:$devId:$nonce".toByteArray()))
        return JSONObject()
            .put("type", "hello")
            .put("device_id", devId)
            .put("device_name", devName)
            .put("os", "android")
            .put("caps", capsJson())
            .put("file_port", 41822)
            .put("nonce_hex", nonce)
            .put("proof_hex", proof)
            .toString().toByteArray(Charsets.UTF_8)
    }

    fun telemetryJson(battery: Int, charging: Boolean, wifiName: String, mediaPlaying: Boolean = false): JSONObject =
        JSONObject()
            .put("type", "telemetry")
            .put("battery", battery)
            .put("charging", charging)
            .put("wifi_name", wifiName)
            .put("rssi_dbm", 0)
            .put("dnd", false)
            .put("media_title", "")
            .put("media_playing", mediaPlaying)

    fun clipboardPushJson(text: String): JSONObject =
        JSONObject().put("type", "clipboard_push").put("text", text)

    fun browseRespJson(scope: String, folderId: String?, pathLabel: String, entries: List<JSONObject>): JSONObject =
        JSONObject()
            .put("type", "browse_resp")
            .put("scope", scope)
            .put("folder_id", folderId)
            .put("path_label", pathLabel)
            .put("entries", JSONArray(entries))

    fun transferToken(secret: ByteArray, mode: String, name: String, size: Long): String =
        ValtroCrypto.hexEncode(ValtroCrypto.hmacSha256(secret, "XFER:$mode:$name:$size".toByteArray()))
}
