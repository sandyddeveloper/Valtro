package com.valtro.companion

import android.Manifest
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import kotlinx.coroutines.delay

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        startServiceWithIntent(intent)
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 10)
        }

        setContent {
            ValtroTheme {
                var showSplash by remember { mutableStateOf(true) }
                var scanning by remember { mutableStateOf(false) }
                val uiState by ValtroLinkService.state.collectAsState()
                val transfer by ValtroLinkService.transfer.collectAsState()
                val activities by ValtroLinkService.activities.collectAsState()
                var availableUpdate by remember { mutableStateOf<AppUpdate?>(null) }
                val prefs = remember { getSharedPreferences("valtro_companion", MODE_PRIVATE) }
                var folderLabel by remember {
                    mutableStateOf(
                        if (prefs.getString("shared_tree_uri", null) != null) "Folder Active" else "Tap to choose",
                    )
                }

                LaunchedEffect(Unit) {
                    ValtroUpdateChecker.checkAsync(this@MainActivity) { found ->
                        availableUpdate = found
                    }
                    delay(850)
                    showSplash = false
                }

                val camPermLauncher = rememberLauncherForActivityResult(
                    ActivityResultContracts.RequestPermission(),
                ) { granted ->
                    if (granted) {
                        scanning = true
                    } else {
                        Toast.makeText(this, "Camera permission is required to scan QR", Toast.LENGTH_SHORT).show()
                    }
                }

                val filePicker = rememberLauncherForActivityResult(
                    ActivityResultContracts.GetMultipleContents(),
                ) { uris ->
                    if (uris.isNotEmpty()) sendUris(uris)
                }

                val folderPicker = rememberLauncherForActivityResult(
                    ActivityResultContracts.OpenDocumentTree(),
                ) { treeUri ->
                    if (treeUri != null) {
                        runCatching {
                            contentResolver.takePersistableUriPermission(
                                treeUri,
                                Intent.FLAG_GRANT_READ_URI_PERMISSION,
                            )
                        }
                        prefs.edit().putString("shared_tree_uri", treeUri.toString()).apply()
                        folderLabel = "Folder Active"
                        ValtroLinkService.addActivity("Shared folder selected")
                    }
                }

                when {
                    showSplash -> ValtroSplashScreen()
                    scanning -> ValtroQrScanner(
                        onScanned = { raw ->
                            scanning = false
                            handlePairUri(raw)
                        },
                        onCancel = { scanning = false },
                    )
                    else -> ValtroHomeScreen(
                        uiState = uiState,
                        transfer = transfer,
                        sharedFolderLabel = folderLabel,
                        activities = activities,
                        onScanQr = {
                            if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                                scanning = true
                            } else {
                                camPermLauncher.launch(Manifest.permission.CAMERA)
                            }
                        },
                        onManualLink = { raw -> handlePairUri(raw) },
                        onUnpair = { ValtroLinkService.unpair(this) },
                        onSendFiles = { filePicker.launch("*/*") },
                        onPickFolder = { folderPicker.launch(null) },
                        onPushClipboard = { pushClipboardToPc() },
                        onBluetoothSettings = {
                            startActivity(Intent(Settings.ACTION_BLUETOOTH_SETTINGS))
                        },
                        availableUpdate = availableUpdate,
                        onInstallUpdate = { upd ->
                            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(upd.assetUrl)))
                        },
                        onDismissUpdate = { upd ->
                            ValtroUpdateChecker.dismiss(this, upd.updatedAt)
                            availableUpdate = null
                        },
                    )
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        startServiceWithIntent(intent)
    }

    private fun startServiceWithIntent(intent: Intent?) {
        intent?.getStringExtra("copy_text")?.takeIf { it.isNotEmpty() }?.let { txt ->
            val cm = getSystemService(CLIPBOARD_SERVICE) as? ClipboardManager
            cm?.setPrimaryClip(android.content.ClipData.newPlainText("Valtro PC", txt))
            Toast.makeText(this, "Copied to clipboard", Toast.LENGTH_SHORT).show()
        }
        val svcIntent = Intent(this, ValtroLinkService::class.java)
        val dataStr = intent?.dataString
        if (dataStr != null && dataStr.startsWith("perch://")) {
            svcIntent.putExtra("pair_uri", dataStr)
        }
        startForegroundService(svcIntent)

        val sharedUris = when (intent?.action) {
            Intent.ACTION_SEND -> listOfNotNull(
                if (Build.VERSION.SDK_INT >= 33) intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                else @Suppress("DEPRECATION") intent.getParcelableExtra(Intent.EXTRA_STREAM),
            )
            Intent.ACTION_SEND_MULTIPLE -> (
                if (Build.VERSION.SDK_INT >= 33) intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                else @Suppress("DEPRECATION") intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                ).orEmpty()
            else -> emptyList()
        }
        if (sharedUris.isNotEmpty()) sendUris(sharedUris)
    }

    private fun handlePairUri(raw: String) {
        if (PairInvite.parse(raw) == null) {
            Toast.makeText(this, "Invalid Valtro QR code", Toast.LENGTH_SHORT).show()
            return
        }
        startForegroundService(Intent(this, ValtroLinkService::class.java).putExtra("pair_uri", raw))
        ValtroLinkService.addActivity("Pairing with PC...")
    }

    private fun pushClipboardToPc() {
        val cm = getSystemService(CLIPBOARD_SERVICE) as? ClipboardManager
        val text = cm?.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString().orEmpty()
        if (text.isBlank()) {
            Toast.makeText(this, "Clipboard is empty", Toast.LENGTH_SHORT).show()
            return
        }
        val ok = ValtroLinkService.pushClipboard(this, text)
        val msg = if (ok) "Sent clipboard to PC" else "Connect to PC first"
        Toast.makeText(this, msg, Toast.LENGTH_SHORT).show()
        if (ok) ValtroLinkService.addActivity("Sent clipboard (${text.take(28)})")
    }

    private fun sendUris(uris: List<Uri>) {
        val inv = ValtroLinkService.savedInvite(this)
        if (inv == null) {
            Toast.makeText(this, "Pair with your PC first", Toast.LENGTH_SHORT).show()
            return
        }
        val devId = ValtroLinkService.deviceId(this)
        Thread {
            var okCount = 0
            for (uri in uris) {
                if (ValtroTransfer.sendUriToPc(this, inv.ip, inv.filePort, devId, inv.secret, uri) != null) {
                    okCount++
                }
            }
            val msg = if (okCount > 0) "Sent $okCount file(s) to PC" else "File transfer failed"
            ValtroLinkService.addActivity(msg)
            runOnUiThread { Toast.makeText(this, msg, Toast.LENGTH_SHORT).show() }
        }.start()
    }
}
