package com.pixelperch.companion

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        handleIncomingIntent(intent)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Surface(Modifier.fillMaxSize()) {
                    CompanionScreen()
                }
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

    @Composable
    private fun CompanionScreen() {
        var uriInput by remember { mutableStateOf("") }
        var status by remember { mutableStateOf(if (PerchLanService.isConnected) "Connected to PC" else "Waiting for pairing") }
        val filePicker = rememberLauncherForActivityResult(ActivityResultContracts.GetMultipleContents()) { uris ->
            val inv = PerchLanService.savedInvite(this)
            if (inv == null) {
                status = "Pair with PC first"
                return@rememberLauncherForActivityResult
            }
            val id = PerchLanService.deviceId(this)
            Thread {
                val ok = uris.count { PerchFileServer.sendUriToPc(this, inv.ip, inv.filePort, id, inv.secret, it) }
                status = "Sent $ok file(s) to PixelPerch Shelf"
            }.start()
        }

        Column(Modifier.fillMaxSize().padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Valtro Mobile", style = MaterialTheme.typography.headlineSmall)
            Text(status, style = MaterialTheme.typography.bodyMedium)

            OutlinedTextField(
                value = uriInput,
                onValueChange = { uriInput = it },
                label = { Text("Paste perch://pair?... link or scan QR") },
                modifier = Modifier.fillMaxWidth(),
            )
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = {
                    val inv = PairInvite.parse(uriInput)
                    if (inv != null) {
                        startForegroundService(Intent(this@MainActivity, PerchLanService::class.java).putExtra("pair_uri", uriInput))
                        status = "Pairing with ${inv.pcName}..."
                    } else {
                        status = "Invalid pairing URI"
                    }
                }) { Text("Pair & Connect") }
                OutlinedButton(onClick = { filePicker.launch("*/*") }) { Text("Send Files") }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { startActivity(Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)) }) { Text("Notification Access") }
                OutlinedButton(onClick = { startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS)) }) { Text("Bluetooth Voice") }
            }
        }
    }
}
