package com.pixelperch.companion

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.BatteryManager
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import org.json.JSONObject
import java.io.DataInputStream
import java.io.DataOutputStream
import java.net.Socket
import java.nio.charset.StandardCharsets
import java.util.UUID
import java.util.concurrent.Executors

class PerchLanService : Service() {
    companion object {
        private const val PREFS = "perch_companion"
        private val sender = Executors.newSingleThreadExecutor()
        @Volatile var isConnected = false
        @Volatile private var activeKey: ByteArray? = null
        @Volatile private var activeOut: DataOutputStream? = null

        fun deviceId(ctx: Context): String {
            val sp = ctx.getSharedPreferences(PREFS, MODE_PRIVATE)
            return sp.getString("device_id", null) ?: ("and-" + UUID.randomUUID().toString().take(8)).also {
                sp.edit().putString("device_id", it).apply()
            }
        }

        fun savedInvite(ctx: Context): PairInvite? {
            val sp = ctx.getSharedPreferences(PREFS, MODE_PRIVATE)
            val ip = sp.getString("ip", null) ?: return null
            val sec = sp.getString("sec", null)?.let { runCatching { PerchCrypto.fromHex(it) }.getOrNull() } ?: return null
            return PairInvite(sp.getString("pc_id", "")!!, sp.getString("pc_name", "PC")!!, ip, sp.getInt("ctrl_port", 41821), sp.getInt("file_port", 41822), sec)
        }

        fun saveInvite(ctx: Context, inv: PairInvite) {
            ctx.getSharedPreferences(PREFS, MODE_PRIVATE).edit()
                .putString("pc_id", inv.pcId)
                .putString("pc_name", inv.pcName)
                .putString("ip", inv.ip)
                .putInt("ctrl_port", inv.ctrlPort)
                .putInt("file_port", inv.filePort)
                .putString("sec", PerchCrypto.toHex(inv.secret))
                .apply()
        }

        fun push(msg: JSONObject) {
            val key = activeKey ?: return
            val out = activeOut ?: return
            sender.execute {
                runCatching {
                    val sealed = PerchCrypto.seal(key, msg.toString().toByteArray(StandardCharsets.UTF_8))
                    out.writeByte(0x01)
                    out.writeInt(sealed.size)
                    out.write(sealed)
                    out.flush()
                }
            }
        }
    }

    @Volatile private var running = true

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        startForegroundNotification()
        PerchCallBridge.register(this)
        PerchFileServer.start(this, { deviceId(this) }, { savedInvite(this)?.secret })
        Thread { connectLoop() }.start()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        intent?.getStringExtra("pair_uri")?.let { raw ->
            PairInvite.parse(raw)?.let {
                saveInvite(this, it)
                Thread { connectOnce(it, freshPair = true) }.start()
            }
        }
        return START_STICKY
    }

    override fun onDestroy() {
        running = false
        PerchFileServer.stop()
        super.onDestroy()
    }

    private fun connectLoop() {
        while (running) {
            val inv = savedInvite(this)
            if (inv != null && !isConnected) {
                connectOnce(inv, freshPair = false)
            } else if (isConnected) {
                emitTelemetry()
            }
            Thread.sleep(5000)
        }
    }

    private fun connectOnce(inv: PairInvite, freshPair: Boolean) {
        val devId = deviceId(this)
        val devName = "${Build.MANUFACTURER} ${Build.MODEL}"
        runCatching {
            Socket(inv.ip, inv.ctrlPort).use { sock ->
                sock.soTimeout = 45_000
                val inp = DataInputStream(sock.getInputStream())
                val out = DataOutputStream(sock.getOutputStream())
                val req = if (freshPair) PerchProtocol.pairRequest(devId, devName, PerchFileServer.localPort, inv.secret)
                else PerchProtocol.hello(devId, devName, PerchFileServer.localPort, inv.secret)
                val body = req.toString().toByteArray(StandardCharsets.UTF_8)
                out.writeByte(0x00)
                out.writeInt(body.size)
                out.write(body)
                out.flush()

                if (inp.readUnsignedByte() != 0x00) return
                val ackLen = inp.readInt()
                inp.readFully(ByteArray(ackLen))

                activeKey = inv.secret
                activeOut = out
                isConnected = true
                emitTelemetry()

                while (running) {
                    val kind = inp.readUnsignedByte()
                    val len = inp.readInt()
                    val frame = ByteArray(len).also { inp.readFully(it) }
                    if (kind == 0x01) {
                        val plain = PerchCrypto.open(inv.secret, frame)
                        handleCommand(JSONObject(String(plain, StandardCharsets.UTF_8)))
                    }
                }
            }
        }
        isConnected = false
        activeOut = null
    }

    private fun handleCommand(msg: JSONObject) {
        when (msg.optString("type")) {
            "notif_reply" -> PerchNotifService.sendInlineReply(msg.optString("id"), msg.optString("text"))
            "notif_dismiss" -> PerchNotifService.dismissNotif(msg.optString("id"))
            "call_cmd" -> PerchCallBridge.handleCommand(this, msg.optString("action"))
            "dial" -> PerchCallBridge.dial(this, msg.optString("number"))
            "remote_cmd" -> PerchRemoteControl.execute(this, msg.optString("cmd"))
            "open_url" -> PerchRemoteControl.openUrl(this, msg.optString("url"))
            "clipboard_push" -> PerchRemoteControl.setClipboard(this, msg.optString("text"))
            "browse_req" -> {
                val scope = msg.optString("scope", "recent")
                push(PerchProtocol.browseResp(scope, PerchFileServer.browse(this, scope)))
            }
        }
    }

    private fun emitTelemetry() {
        val bm = getSystemService(BATTERY_SERVICE) as? BatteryManager
        val pct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: 100
        val chg = bm?.isCharging ?: false
        push(PerchProtocol.telemetry(pct, chg, "Wi-Fi", -50, false))
    }

    private fun startForegroundNotification() {
        val ch = NotificationChannel("perch_sync", "PixelPerch Sync", NotificationManager.IMPORTANCE_MIN)
        getSystemService(NotificationManager::class.java)?.createNotificationChannel(ch)
        val n = NotificationCompat.Builder(this, "perch_sync")
            .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
            .setContentTitle("Valtro Mobile")
            .setContentText("Connected over same Wi-Fi")
            .build()
        startForeground(4182, n)
    }
}
