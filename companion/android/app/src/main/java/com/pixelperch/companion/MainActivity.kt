package com.pixelperch.companion

import android.Manifest
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import kotlinx.coroutines.delay

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        handleIncomingIntent(intent)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme(primary = ValtroColors.Cyan, background = ValtroColors.BgTop)) {
                CompanionScreen()
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleIncomingIntent(intent)
    }

    private fun handleIncomingIntent(intent: Intent?) {
        intent ?: return
        startForegroundService(Intent(this, PerchLanService::class.java))
        if (intent.action == Intent.ACTION_VIEW && intent.dataString?.startsWith("perch://pair") == true) {
            startService(Intent(this, PerchLanService::class.java).putExtra("pair_uri", intent.dataString))
        }
        val sharedUris = when (intent.action) {
            Intent.ACTION_SEND -> listOfNotNull(intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))
            Intent.ACTION_SEND_MULTIPLE -> intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).orEmpty()
            else -> emptyList()
        }
        if (sharedUris.isNotEmpty()) {
            val inv = PerchLanService.savedInvite(this) ?: return
            val id = PerchLanService.deviceId(this)
            Thread { sharedUris.forEach { PerchFileServer.sendUriToPc(this, inv.ip, inv.filePort, id, inv.secret, it) } }.start()
        }
        intent.getStringExtra(Intent.EXTRA_TEXT)?.takeIf { intent.action == Intent.ACTION_SEND && it.isNotBlank() }?.let { txt ->
            PerchLanService.push(org.json.JSONObject().put("type", "clipboard_push").put("text", txt))
        }
    }

    private fun hasNotifAccess(): Boolean {
        val cn = ComponentName(this, PerchNotifService::class.java).flattenToString()
        val enabled = Settings.Secure.getString(contentResolver, "enabled_notification_listeners").orEmpty()
        return enabled.contains(cn)
    }

    private fun pairWithUri(raw: String): String {
        val inv = PairInvite.parse(raw.trim()) ?: return "Invalid pairing link"
        startForegroundService(Intent(this, PerchLanService::class.java).putExtra("pair_uri", raw.trim()))
        return "Connecting to ${inv.pcName} (${inv.ip})..."
    }

    @Composable
    private fun CompanionScreen() {
        var uriInput by remember { mutableStateOf("") }
        var scanning by remember { mutableStateOf(false) }
        var connected by remember { mutableStateOf(PerchLanService.isConnected) }
        var notifEnabled by remember { mutableStateOf(hasNotifAccess()) }
        var savedPc by remember { mutableStateOf(PerchLanService.savedInvite(this)?.pcName) }
        var status by remember { mutableStateOf(if (connected) "Connected on same Wi-Fi" else "Scan QR on Valtro PC to connect") }

        LaunchedEffect(Unit) {
            while (true) {
                connected = PerchLanService.isConnected
                notifEnabled = hasNotifAccess()
                savedPc = PerchLanService.savedInvite(this@MainActivity)?.pcName
                delay(1500)
            }
        }

        val camPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (granted) scanning = true else status = "Camera permission is needed to scan QR"
        }
        val filePicker = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
            val inv = PerchLanService.savedInvite(this)
            if (inv == null) { status = "Pair with your PC first"; return@rememberLauncherForActivityResult }
            val id = PerchLanService.deviceId(this)
            Thread {
                val ok = uris.count { PerchFileServer.sendUriToPc(this, inv.ip, inv.filePort, id, inv.secret, it) }
                status = "Sent $ok file(s) to Valtro Shelf"
            }.start()
        }
        val folderPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
            if (tree != null) {
                contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                getSharedPreferences("perch_companion", MODE_PRIVATE).edit().putString("tree_uri", tree.toString()).apply()
                status = "Shared folder linked for PC browsing"
            }
        }

        if (scanning) {
            QrScannerSheet(
                onScanned = { code -> scanning = false; uriInput = code; status = pairWithUri(code) },
                onClose = { scanning = false }
            )
            return
        }

        Box(Modifier.fillMaxSize().background(ValtroColors.BgBrush).statusBarsPadding()) {
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                ValtroHeader(connected, savedPc)

                GlassCard {
                    Text("Connect to Windows PC", color = ValtroColors.Text, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                    Text(status, color = ValtroColors.Cyan, fontSize = 13.sp)
                    Button(
                        onClick = {
                            if (ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                                scanning = true
                            } else camPerm.launch(Manifest.permission.CAMERA)
                        },
                        modifier = Modifier.fillMaxWidth().height(48.dp),
                        shape = RoundedCornerShape(14.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = ValtroColors.Cyan, contentColor = Color(0xFF061018))
                    ) { Text("Scan Valtro QR Code", fontWeight = FontWeight.Bold, fontSize = 15.sp) }

                    OutlinedTextField(
                        value = uriInput,
                        onValueChange = { uriInput = it },
                        placeholder = { Text("Or paste perch://pair?... link", color = ValtroColors.Subtext, fontSize = 13.sp) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(12.dp),
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedBorderColor = ValtroColors.Cyan,
                            unfocusedBorderColor = ValtroColors.CardBorder,
                            focusedTextColor = ValtroColors.Text,
                            unfocusedTextColor = ValtroColors.Text
                        )
                    )
                    if (uriInput.isNotBlank()) {
                        OutlinedButton(onClick = { status = pairWithUri(uriInput) }, modifier = Modifier.fillMaxWidth(), shape = RoundedCornerShape(12.dp)) {
                            Text("Pair & Connect", color = ValtroColors.Text)
                        }
                    }
                }

                Text("Quick Actions & Permissions", color = ValtroColors.Subtext, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    ActionTile("Send Files", "Push photos & docs to PC", ValtroColors.Cyan, Modifier.weight(1f)) { filePicker.launch("*/*") }
                    ActionTile("Shared Folder", "Let PC browse a folder", ValtroColors.Indigo, Modifier.weight(1f)) { folderPicker.launch(null) }
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    ActionTile(
                        "Notifications",
                        if (notifEnabled) "Enabled ✓" else "Tap to allow access",
                        if (notifEnabled) ValtroColors.Green else Color(0xFFF59E0B),
                        Modifier.weight(1f)
                    ) { startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)) }
                    ActionTile("Bluetooth Audio", "Pair PC for voice audio", Color(0xFFA78BFA), Modifier.weight(1f)) {
                        startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS))
                    }
                }
            }
        }
    }
}
