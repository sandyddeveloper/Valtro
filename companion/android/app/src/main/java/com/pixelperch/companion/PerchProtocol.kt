package com.pixelperch.companion

import android.net.Uri
import org.json.JSONArray
import org.json.JSONObject

data class PairInvite(
    val pcId: String,
    val pcName: String,
    val ip: String,
    val ctrlPort: Int,
    val filePort: Int,
    val secret: ByteArray,
) {
    companion object {
        fun parse(raw: String): PairInvite? {
            val uri = Uri.parse(raw.trim())
            if (uri.scheme != "perch" || uri.host != "pair") return null
            val ip = uri.getQueryParameter("ip") ?: return null
            val port = uri.getQueryParameter("p")?.toIntOrNull() ?: return null
            val filePort = uri.getQueryParameter("fp")?.toIntOrNull() ?: 41822
            val id = uri.getQueryParameter("id") ?: return null
            val name = uri.getQueryParameter("n") ?: "Windows PC"
            val sec = uri.getQueryParameter("s")?.let { runCatching { PerchCrypto.fromHex(it) }.getOrNull() } ?: return null
            if (sec.size != 32) return null
            return PairInvite(id, name, ip, port, filePort, sec)
        }
    }
}

object PerchProtocol {
    fun pairRequest(deviceId: String, name: String, filePort: Int, secret: ByteArray): JSONObject {
        val proof = PerchCrypto.toHex(PerchCrypto.hmacSha256(secret, "PAIR:$deviceId"))
        return JSONObject()
            .put("type", "pair_request")
            .put("device_id", deviceId)
            .put("device_name", name)
            .put("os", "android")
            .put("caps", androidCaps())
            .put("file_port", filePort)
            .put("proof_hex", proof)
    }

    fun hello(deviceId: String, name: String, filePort: Int, secret: ByteArray): JSONObject {
        val nonce = PerchCrypto.toHex(PerchCrypto.randomBytes(16))
        val proof = PerchCrypto.toHex(PerchCrypto.hmacSha256(secret, "HELLO:$deviceId:$nonce"))
        return JSONObject()
            .put("type", "hello")
            .put("device_id", deviceId)
            .put("device_name", name)
            .put("os", "android")
            .put("caps", androidCaps())
            .put("file_port", filePort)
            .put("nonce_hex", nonce)
            .put("proof_hex", proof)
    }

    fun telemetry(battery: Int, charging: Boolean, wifi: String, rssi: Int, dnd: Boolean): JSONObject =
        JSONObject()
            .put("type", "telemetry")
            .put("battery", battery)
            .put("charging", charging)
            .put("wifi_name", wifi)
            .put("rssi_dbm", rssi)
            .put("dnd", dnd)
            .put("media_title", "")
            .put("media_playing", false)

    fun notif(id: String, app: String, pkg: String, title: String, body: String, canReply: Boolean): JSONObject =
        JSONObject()
            .put("type", "notif")
            .put("id", id)
            .put("app", app)
            .put("package", pkg)
            .put("title", title)
            .put("body", body)
            .put("time_ms", System.currentTimeMillis())
            .put("can_reply", canReply)

    fun callState(id: String, caller: String, number: String, phase: String): JSONObject =
        JSONObject()
            .put("type", "call_state")
            .put("id", id)
            .put("caller", caller)
            .put("number", number)
            .put("phase", phase)
            .put("started_at_ms", System.currentTimeMillis())

    fun browseResp(scope: String, items: List<JSONObject>): JSONObject =
        JSONObject().put("type", "browse_resp").put("scope", scope).put("entries", JSONArray(items))

    private fun androidCaps(): JSONObject =
        JSONObject()
            .put("notifications", true)
            .put("inline_reply", true)
            .put("file_share", true)
            .put("file_browse", true)
            .put("call_ctrl", true)
            .put("media_ctrl", true)
            .put("screen_mirror", false)
}
