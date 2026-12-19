package com.valtro.companion

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun ValtroHomeScreen(
    uiState: LinkUiState,
    transfer: TransferProgress?,
    sharedFolderLabel: String,
    activities: List<String>,
    onScanQr: () -> Unit,
    onManualLink: (String) -> Unit,
    onUnpair: () -> Unit,
    onSendFiles: () -> Unit,
    onPickFolder: () -> Unit,
    onPushClipboard: () -> Unit,
    onBluetoothSettings: () -> Unit,
    availableUpdate: AppUpdate? = null,
    onInstallUpdate: (AppUpdate) -> Unit = {},
    onDismissUpdate: (AppUpdate) -> Unit = {},
) {
    var showLinkDialog by remember { mutableStateOf(false) }
    var linkInput by remember { mutableStateOf("") }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(ValtroColors.Background)
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 20.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Surface(
                    modifier = Modifier.size(40.dp),
                    shape = RoundedCornerShape(12.dp),
                    color = Color(0xFF0A0F1D),
                ) {
                    Image(
                        painter = painterResource(id = R.drawable.ic_launcher_foreground),
                        contentDescription = "Valtro",
                        modifier = Modifier.padding(4.dp),
                    )
                }
                Spacer(modifier = Modifier.width(12.dp))
                Column {
                    Text("Valtro Mobile", fontSize = 20.sp, fontWeight = FontWeight.Bold, color = ValtroColors.OnSurface)
                    Text("Companion Link", fontSize = 12.sp, color = ValtroColors.OnSurfaceVariant)
                }
            }
            StatusPill(connected = uiState.connected)
        }

        Spacer(modifier = Modifier.height(18.dp))

        if (availableUpdate != null) {
            UpdateBannerCard(
                update = availableUpdate,
                onInstall = { onInstallUpdate(availableUpdate) },
                onDismiss = { onDismissUpdate(availableUpdate) },
            )
            Spacer(modifier = Modifier.height(12.dp))
        }

        ConnectionCard(
            uiState = uiState,
            onScanQr = onScanQr,
            onPasteLink = { showLinkDialog = true },
            onUnpair = onUnpair,
        )

        if (transfer != null) {
            Spacer(modifier = Modifier.height(14.dp))
            TransferProgressCard(transfer)
        }

        Spacer(modifier = Modifier.height(20.dp))
        Text("Quick Actions", fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = ValtroColors.OnSurfaceVariant)
        Spacer(modifier = Modifier.height(10.dp))

        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            ActionTile(
                modifier = Modifier.weight(1f),
                title = "Send Files",
                subtitle = "Photos & docs to PC",
                accent = ValtroColors.Primary,
                icon = { UploadIcon(ValtroColors.Primary) },
                onClick = onSendFiles,
            )
            ActionTile(
                modifier = Modifier.weight(1f),
                title = "Shared Folder",
                subtitle = sharedFolderLabel,
                accent = ValtroColors.Secondary,
                icon = { FolderIcon(ValtroColors.Secondary) },
                onClick = onPickFolder,
            )
        }

        Spacer(modifier = Modifier.height(12.dp))

        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            ActionTile(
                modifier = Modifier.weight(1f),
                title = "Push Clipboard",
                subtitle = "Copy text to PC",
                accent = ValtroColors.Primary,
                icon = { ClipboardIcon(ValtroColors.Primary) },
                onClick = onPushClipboard,
            )
            ActionTile(
                modifier = Modifier.weight(1f),
                title = "Bluetooth Audio",
                subtitle = "Open audio settings",
                accent = ValtroColors.Secondary,
                icon = { BluetoothIcon(ValtroColors.Secondary) },
                onClick = onBluetoothSettings,
            )
        }

        Spacer(modifier = Modifier.height(22.dp))
        Text("Recent Activity", fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = ValtroColors.OnSurfaceVariant)
        Spacer(modifier = Modifier.height(8.dp))

        Card(
            modifier = Modifier.fillMaxWidth(),
            shape = RoundedCornerShape(18.dp),
            colors = CardDefaults.cardColors(containerColor = ValtroColors.SurfaceCard),
            border = BorderStroke(1.dp, ValtroColors.Outline.copy(alpha = 0.55f)),
        ) {
            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (activities.isEmpty()) {
                    Text("No transfers yet. Scan App QR on your PC to start.", fontSize = 13.sp, color = ValtroColors.OnSurfaceVariant)
                } else {
                    activities.take(6).forEach { item ->
                        Text(item, fontSize = 13.sp, color = ValtroColors.OnSurface)
                    }
                }
            }
        }
    }

    if (showLinkDialog) {
        AlertDialog(
            onDismissRequest = { showLinkDialog = false },
            title = { Text("Paste Pairing Link") },
            text = {
                OutlinedTextField(
                    value = linkInput,
                    onValueChange = { linkInput = it },
                    placeholder = { Text("perch://pair?v=1&ip=...") },
                    singleLine = true,
                )
            },
            confirmButton = {
                Button(onClick = {
                    val trimmed = linkInput.trim()
                    if (trimmed.startsWith("perch://")) onManualLink(trimmed)
                    showLinkDialog = false
                }) { Text("Connect") }
            },
            dismissButton = {
                TextButton(onClick = { showLinkDialog = false }) { Text("Cancel") }
            },
        )
    }
}
