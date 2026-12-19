package com.pixelperch.companion

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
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
            MaterialTheme(colorScheme = lightColorScheme(primary = ValtroColors.Primary, background = ValtroColors.Surface)) {
                var showSplash by remember { mutableStateOf(true) }
                LaunchedEffect(Unit) { delay(1100); showSplash = false }
                if (showSplash) ValtroSplashScreen() else ValtroHomeScreen()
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

    private fun pairWithUri(raw: String): String {
        val inv = PairInvite.parse(raw.trim()) ?: return "Invalid pairing link"
        startForegroundService(Intent(this, PerchLanService::class.java).putExtra("pair_uri", raw.trim()))
        return "Connecting to ${inv.pcName} (${inv.ip})..."
    }

    @Composable
    private fun ValtroHomeScreen() {
        var uriInput by remember { mutableStateOf("") }
        var showManual by remember { mutableStateOf(false) }
        var scanning by remember { mutableStateOf(false) }
        var connected by remember { mutableStateOf(PerchLanService.isConnected) }
        var invite by remember { mutableStateOf(PerchLanService.savedInvite(this)) }
        var statusLine by remember { mutableStateOf("Ready for local Wi-Fi transfer") }
        var lastFile by remember { mutableStateOf("No recent transfer yet") }

        LaunchedEffect(Unit) {
            while (true) {
                connected = PerchLanService.isConnected
                invite = PerchLanService.savedInvite(this@MainActivity)
                delay(1500)
            }
        }

        val camPerm = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            if (granted) scanning = true else statusLine = "Camera permission needed to scan QR"
        }
        val filePicker = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
            val inv = PerchLanService.savedInvite(this)
            if (inv == null) { statusLine = "Pair with your PC first"; return@rememberLauncherForActivityResult }
            val id = PerchLanService.deviceId(this)
            Thread {
                val ok = uris.count { PerchFileServer.sendUriToPc(this, inv.ip, inv.filePort, id, inv.secret, it) }
                lastFile = "$ok file(s) sent to Valtro Shelf"
            }.start()
        }
        val folderPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
            if (tree != null) {
                contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                getSharedPreferences("perch_companion", MODE_PRIVATE).edit().putString("tree_uri", tree.toString()).apply()
                lastFile = "Shared folder linked for PC"
            }
        }

        if (scanning) {
            QrScannerSheet(
                onScanned = { code -> scanning = false; uriInput = code; statusLine = pairWithUri(code) },
                onClose = { scanning = false }
            )
            return
        }

        Box(Modifier.fillMaxSize().background(ValtroColors.BgGradient).statusBarsPadding().navigationBarsPadding()) {
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
                StitchHeader(connected = connected) { showManual = !showManual }

                FrostedCard {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.Top) {
                        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(ValtroColors.SurfaceLow), contentAlignment = Alignment.Center) {
                                Text("PC", color = ValtroColors.Primary, fontWeight = FontWeight.Bold, fontSize = 13.sp)
                            }
                            Column {
                                Text(invite?.pcName ?: "Windows PC", color = ValtroColors.OnSurface, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                                Text(invite?.let { "Last seen · ${it.ip}" } ?: statusLine, color = ValtroColors.OnSurfaceVariant, fontSize = 12.sp, fontFamily = FontFamily.Monospace)
                            }
                        }
                        Surface(shape = RoundedCornerShape(99.dp), color = ValtroColors.SurfaceContainer) {
                            Text("Local", color = ValtroColors.OnSurfaceVariant, fontSize = 11.5.sp, modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp))
                        }
                    }

                    Surface(shape = RoundedCornerShape(12.dp), color = ValtroColors.SurfaceLow, border = BorderStroke(1.dp, ValtroColors.OutlineVariant)) {
                        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text("Open the camera scanner and point it at your PC screen to connect over Wi-Fi:", color = ValtroColors.OnSurfaceVariant, fontSize = 13.5.sp, lineHeight = 19.sp)
                            Text("Valtro → Phone → Pair → App QR", color = ValtroColors.Primary, fontSize = 12.5.sp, fontFamily = FontFamily.Monospace, fontWeight = FontWeight.Medium)
                        }
                    }

                    Button(
                        onClick = {
                            if (ContextCompat.checkSelfPermission(this@MainActivity, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                                scanning = true
                            } else camPerm.launch(Manifest.permission.CAMERA)
                        },
                        modifier = Modifier.fillMaxWidth().height(50.dp),
                        shape = RoundedCornerShape(14.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = ValtroColors.Primary, contentColor = ValtroColors.OnPrimary)
                    ) { Text("Scan Valtro QR Code", fontWeight = FontWeight.SemiBold, fontSize = 15.sp) }

                    if (showManual) {
                        OutlinedTextField(
                            value = uriInput, onValueChange = { uriInput = it },
                            placeholder = { Text("Paste perch://pair?... link") }, singleLine = true,
                            modifier = Modifier.fillMaxWidth(), shape = RoundedCornerShape(12.dp)
                        )
                        OutlinedButton(onClick = { statusLine = pairWithUri(uriInput) }, modifier = Modifier.fillMaxWidth(), shape = RoundedCornerShape(12.dp)) {
                            Text("Pair via Link")
                        }
                    }
                }

                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    Text("Quick Actions", color = ValtroColors.OnSurface, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                    Text("Wi-Fi & Bluetooth", color = ValtroColors.OnSurfaceVariant, fontSize = 12.5.sp)
                }

                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    StitchActionTile("Send Files", "Drop files to PC", ValtroColors.SurfaceLow, ValtroColors.Primary, "↑", modifier = Modifier.weight(1f)) {
                        filePicker.launch("*/*")
                    }
                    StitchActionTile("Shared Folder", "Sync phone folder", ValtroColors.SecondaryContainer, ValtroColors.Secondary, "▤", modifier = Modifier.weight(1f)) {
                        folderPicker.launch(null)
                    }
                }
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    StitchActionTile(
                        "Push Clipboard", "Send copied text to PC",
                        ValtroColors.SurfaceLow, ValtroColors.Primary, "⎘", modifier = Modifier.weight(1f)
                    ) {
                        val cm = getSystemService(CLIPBOARD_SERVICE) as android.content.ClipboardManager
                        val clip = cm.primaryClip?.getItemAt(0)?.coerceToText(this@MainActivity)?.toString().orEmpty()
                        if (clip.isNotBlank()) {
                            PerchLanService.push(org.json.JSONObject().put("type", "clipboard_push").put("text", clip))
                            lastFile = "Clipboard sent to PC"
                        } else {
                            statusLine = "Clipboard is empty"
                        }
                    }
                    StitchActionTile("Bluetooth Audio", "Route PC sound here", ValtroColors.SecondaryContainer, ValtroColors.Secondary, "♫", dot = true, modifier = Modifier.weight(1f)) {
                        startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS))
                    }
                }

                Surface(shape = RoundedCornerShape(16.dp), color = ValtroColors.CardWhite, border = BorderStroke(1.dp, ValtroColors.OutlineVariant)) {
                    Row(Modifier.fillMaxWidth().padding(14.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                        Column {
                            Text("Recent Activity", color = ValtroColors.OnSurface, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                            Text(lastFile, color = ValtroColors.OnSurfaceVariant, fontSize = 12.sp)
                        }
                        Text(if (connected) "Online" else "Idle", color = ValtroColors.Secondary, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
                    }
                }
            }
        }
    }
}
