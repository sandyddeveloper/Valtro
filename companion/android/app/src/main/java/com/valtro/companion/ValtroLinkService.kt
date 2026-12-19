package com.valtro.companion

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.media.AudioManager
import android.os.BatteryManager
import android.os.Build
import android.os.IBinder
import android.util.Log
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.json.JSONObject
import java.io.DataInputStream
import java.io.DataOutputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.util.UUID

data class TransferProgress(
    val name: String,
    val done: Long,
    val total: Long,
    val sending: Boolean,
)

data class LinkUiState(
    val connected: Boolean = false,
    val pcName: String? = null,
    val pcIp: String? = null,
    val discovered: DiscoveredPc? = null,
    val status: String = "Scan QR or discover PC on same Wi-Fi",
)

class ValtroLinkService : Service() {
    @Volatile private var running = true
    @Volatile private var pairingInFlight = false
    @Volatile private var activeOut: DataOutputStream? = null
    @Volatile private var activeSecret: ByteArray? = null

    override fun onCreate() {
        super.onCreate()
        instance = this
        startForegroundNotification()
        ValtroTransfer.startServer(this, 41822) { addActivity(it) }
        Thread { discoveryLoop() }.start()
        Thread { controlLoop() }.start()
        Thread { telemetryLoop() }.start()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        intent?.getStringExtra("pair_uri")?.let { raw ->
            PairInvite.parse(raw)?.let { inv ->
                saveInvite(this, inv, paired = false)
                pairingInFlight = true
                updateState { it.copy(pcName = inv.pcName, pcIp = inv.ip, status = "Connecting to ${inv.pcName}...") }
                Thread {
                    try {
                        runSession(inv, isFirstPair = true)
                    } finally {
                        pairingInFlight = false
                    }
                }.start()
            }
        }
        return START_STICKY
    }

    override fun onDestroy() {
        running = false
        ValtroTransfer.stopServer()
        ValtroRemoteActions.stopRinging()
        if (instance === this) instance = null
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun discoveryLoop() {
        while (running) {
            if (!_state.value.connected) {
                runCatching {
                    DatagramSocket().use { sock ->
                        sock.broadcast = true
                        sock.soTimeout = 1500
                        val msg = "PERCH_DISCOVER_V1".toByteArray(Charsets.UTF_8)
                        sock.send(DatagramPacket(msg, msg.size, InetAddress.getByName("255.255.255.255"), 41820))
                        val buf = ByteArray(1024)
                        val pkt = DatagramPacket(buf, buf.size)
                        sock.receive(pkt)
                        val j = JSONObject(String(pkt.data, 0, pkt.length, Charsets.UTF_8))
                        val pc = DiscoveredPc(
                            pcId = j.optString("pc_id"),
                            pcName = j.optString("pc_name", "Windows PC"),
                            ip = j.optString("ip", pkt.address.hostAddress ?: ""),
                            ctrlPort = j.optInt("ctrl_port", 41821),
                            filePort = j.optInt("file_port", 41822),
                            pairingOpen = j.optBoolean("pairing", false),
                        )
                        if (pc.ip.isNotBlank()) updateState { it.copy(discovered = pc) }
                    }
                }
            }
            Thread.sleep(3000)
        }
    }

    private fun controlLoop() {
        while (running) {
            val inv = if (isPaired(this) && !pairingInFlight) savedInvite(this) else null
            if (inv != null && !_state.value.connected) {
                runSession(inv, isFirstPair = false)
            }
            Thread.sleep(3000)
        }
    }

    private fun telemetryLoop() {
        while (running) {
            Thread.sleep(20_000)
            if (_state.value.connected) {
                push(emitTelemetry())
            }
        }
    }

    private fun runSession(inv: PairInvite, isFirstPair: Boolean) {
        val devId = deviceId(this)
        runCatching {
            Socket().use { sock ->
                sock.connect(InetSocketAddress(inv.ip, inv.ctrlPort), 4000)
                sock.soTimeout = 30000
                val inp = DataInputStream(sock.getInputStream())
                val out = DataOutputStream(sock.getOutputStream())
                val hs = if (isFirstPair) ValtroProtocol.pairRequestJson(devId, Build.MODEL, inv.secret)
                else ValtroProtocol.helloJson(devId, Build.MODEL, inv.secret)
                ValtroProtocol.writeFrame(out, ValtroProtocol.FRAME_HANDSHAKE, hs)
                val (type, _) = ValtroProtocol.readFrame(inp)
                if (type != ValtroProtocol.FRAME_HANDSHAKE) return
                sock.soTimeout = 0
                if (isFirstPair) markPaired(this, true)
                activeOut = out
                activeSecret = inv.secret
                updateState { it.copy(connected = true, pcName = inv.pcName, pcIp = inv.ip, status = "Connected to ${inv.pcName}") }
                addActivity("Connected to ${inv.pcName}")
                push(emitTelemetry())
                while (running && !sock.isClosed) {
                    val (ft, payload) = ValtroProtocol.readFrame(inp)
                    if (ft == ValtroProtocol.FRAME_ENCRYPTED) {
                        val plain = ValtroCrypto.decryptGcm(inv.secret, payload)
                        handleCommand(JSONObject(String(plain, Charsets.UTF_8)))
                    }
                }
            }
        }.onFailure { err ->
            Log.w("ValtroLink", "session failed (firstPair=$isFirstPair ip=${inv.ip})", err)
            updateState {
                it.copy(
                    connected = false,
                    status = when {
                        isFirstPair -> "Pair rejected or timed out — tap New QR on PC"
                        isPaired(this) -> "Reconnecting to ${inv.pcName}..."
                        else -> "Scan QR on Valtro PC"
                    },
                )
            }
        }
        activeOut = null
        updateState { it.copy(connected = false) }
    }

    private fun handleCommand(msg: JSONObject) {
        when (msg.optString("type")) {
            "browse_req" -> {
                val scope = msg.optString("scope", "recent")
                val folderId = msg.optString("folder_id").takeIf { it.isNotBlank() }
                val (label, entries) = ValtroTransfer.browseSharedFolder(this, scope, folderId)
                push(ValtroProtocol.browseRespJson(scope, folderId, label, entries))
            }
            "ping" -> push(JSONObject().put("type", "pong").put("ts", msg.optLong("ts")))
            else -> ValtroRemoteActions.handle(this, msg) { addActivity(it) }
        }
    }

    private fun emitTelemetry(): JSONObject {
        val bm = getSystemService(BATTERY_SERVICE) as? BatteryManager
        val pct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: 100
        val am = getSystemService(AUDIO_SERVICE) as? AudioManager
        val playing = am?.isMusicActive ?: false
        return ValtroProtocol.telemetryJson(pct.coerceIn(0, 100), bm?.isCharging ?: false, "Wi-Fi", playing)
    }

    private fun push(msg: JSONObject) {
        val out = activeOut ?: return
        val sec = activeSecret ?: return
        Thread {
            runCatching {
                val enc = ValtroCrypto.encryptGcm(sec, msg.toString().toByteArray(Charsets.UTF_8))
                synchronized(out) { ValtroProtocol.writeFrame(out, ValtroProtocol.FRAME_ENCRYPTED, enc) }
            }
        }.start()
    }

    private fun startForegroundNotification() {
        val nm = getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(NotificationChannel("valtro_link", "Valtro Wi-Fi Link", NotificationManager.IMPORTANCE_LOW))
        val notif = android.app.Notification.Builder(this, "valtro_link")
            .setContentTitle("Valtro Mobile")
            .setContentText("Wi-Fi companion ready")
            .setSmallIcon(android.R.drawable.stat_sys_data_bluetooth)
            .build()
        startForeground(42, notif)
    }

    companion object {
        @Volatile private var instance: ValtroLinkService? = null
        private val _state = MutableStateFlow(LinkUiState())
        val state: StateFlow<LinkUiState> = _state
        private val _activities = MutableStateFlow<List<String>>(emptyList())
        val activities: StateFlow<List<String>> = _activities
        private val _transfer = MutableStateFlow<TransferProgress?>(null)
        val transfer: StateFlow<TransferProgress?> = _transfer

        fun updateTransfer(progress: TransferProgress?) {
            _transfer.value = progress
        }

        fun updateState(fn: (LinkUiState) -> LinkUiState) {
            _state.value = fn(_state.value)
        }

        fun addActivity(entry: String) {
            val cur = _activities.value
            _activities.value = (listOf(entry) + cur.filterNot { it == entry && cur.firstOrNull() == entry }).take(20)
        }

        fun deviceId(ctx: Context): String {
            val prefs = ctx.getSharedPreferences("valtro_companion", MODE_PRIVATE)
            return prefs.getString("dev_id", null) ?: UUID.randomUUID().toString().also {
                prefs.edit().putString("dev_id", it).apply()
            }
        }

        fun saveInvite(ctx: Context, inv: PairInvite, paired: Boolean = false) {
            ctx.getSharedPreferences("valtro_companion", MODE_PRIVATE).edit()
                .putString("ip", inv.ip).putInt("p", inv.ctrlPort).putInt("fp", inv.filePort)
                .putString("pc_id", inv.pcId).putString("pc_name", inv.pcName)
                .putString("secret", ValtroCrypto.hexEncode(inv.secret))
                .putBoolean("paired", paired).apply()
        }

        fun markPaired(ctx: Context, paired: Boolean) {
            ctx.getSharedPreferences("valtro_companion", MODE_PRIVATE).edit().putBoolean("paired", paired).apply()
        }

        fun isPaired(ctx: Context): Boolean =
            ctx.getSharedPreferences("valtro_companion", MODE_PRIVATE).getBoolean("paired", false)

        fun savedInvite(ctx: Context): PairInvite? {
            val p = ctx.getSharedPreferences("valtro_companion", MODE_PRIVATE)
            val ip = p.getString("ip", null) ?: return null
            val sec = p.getString("secret", null)?.let { ValtroCrypto.hexDecode(it) } ?: return null
            return PairInvite(ip, p.getInt("p", 41821), p.getInt("fp", 41822), p.getString("pc_id", "") ?: "", p.getString("pc_name", "Valtro PC") ?: "Valtro PC", sec)
        }

        fun sendJson(msg: JSONObject): Boolean {
            val svc = instance ?: return false
            if (svc.activeOut == null || svc.activeSecret == null) return false
            svc.push(msg)
            return true
        }

        fun unpair(ctx: Context) {
            ctx.getSharedPreferences("valtro_companion", MODE_PRIVATE).edit()
                .remove("ip").remove("p").remove("fp").remove("pc_id").remove("pc_name").remove("secret").remove("paired")
                .apply()
            instance?.activeOut = null
            instance?.activeSecret = null
            updateState { LinkUiState(discovered = it.discovered, status = "Unpaired — scan QR to connect") }
            addActivity("Unpaired from PC")
        }

        fun pushClipboard(ctx: Context, text: String): Boolean {
            val ok = sendJson(ValtroProtocol.clipboardPushJson(text))
            if (!ok) ctx.startForegroundService(Intent(ctx, ValtroLinkService::class.java))
            return ok
        }
    }
}
