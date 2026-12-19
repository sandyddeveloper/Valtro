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

    fun pairRequestJson(devId: String, devName: String, secret: ByteArray): ByteArray {
        val proof = ValtroCrypto.hexEncode(ValtroCrypto.hmacSha256(secret, "PAIR:$devId".toByteArray()))
        return JSONObject()
            .put("type", "pair_request")
            .put("device_id", devId)
            .put("device_name", devName)
            .put("os", "android")
            .put("caps", JSONObject().put("notifications", false).put("calls", false).put("files", true).put("media", true))
            .put("proof_hex", proof)
            .toString().toByteArray(Charsets.UTF_8)
    }

    fun helloJson(devId: String, secret: ByteArray): ByteArray {
        val nonce = ValtroCrypto.hexEncode(ValtroCrypto.randomBytes(16))
        val proof = ValtroCrypto.hexEncode(ValtroCrypto.hmacSha256(secret, "HELLO:$devId:$nonce".toByteArray()))
        return JSONObject()
            .put("type", "hello")
            .put("device_id", devId)
            .put("nonce_hex", nonce)
            .put("proof_hex", proof)
            .toString().toByteArray(Charsets.UTF_8)
    }

    fun telemetryJson(battery: Int, charging: Boolean, wifiName: String): JSONObject =
        JSONObject().put("type", "telemetry").put("battery", battery).put("charging", charging).put("wifi_name", wifiName)

    fun browseRespJson(scope: String, entries: List<JSONObject>): JSONObject =
        JSONObject().put("type", "browse_resp").put("scope", scope).put("entries", JSONArray(entries))

    fun transferToken(secret: ByteArray, mode: String, name: String, size: Long): String =
        ValtroCrypto.hexEncode(ValtroCrypto.hmacSha256(secret, "XFER:$mode:$name:$size".toByteArray()))
}
