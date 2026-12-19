package com.valtro.companion

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun ValtroSplashScreen() {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(
                Brush.verticalGradient(
                    listOf(Color(0xFF0A0F1D), Color(0xFF101D3B), Color(0xFF0037B0)),
                ),
            ),
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Surface(
                modifier = Modifier.size(96.dp),
                shape = RoundedCornerShape(24.dp),
                color = Color(0xFF141E36),
                border = BorderStroke(1.dp, Color(0x3386F2E4)),
            ) {
                Image(
                    painter = painterResource(id = R.drawable.ic_launcher_foreground),
                    contentDescription = "Valtro Logo",
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(12.dp),
                )
            }
            Spacer(modifier = Modifier.height(20.dp))
            Text(
                text = "Valtro Mobile",
                color = Color.White,
                fontSize = 26.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.5).sp,
            )
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = "Fast LAN Bridge for Windows",
                color = ValtroColors.SecondaryMint,
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
            )
        }
    }
}

@Composable
fun StatusPill(connected: Boolean) {
    val bg = if (connected) ValtroColors.SuccessBg else ValtroColors.WarningBg
    val fg = if (connected) ValtroColors.SuccessText else ValtroColors.WarningText
    Surface(shape = RoundedCornerShape(999.dp), color = bg) {
        Row(
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(modifier = Modifier.size(8.dp).clip(CircleShape).background(fg))
            Spacer(modifier = Modifier.width(6.dp))
            Text(
                text = if (connected) "Connected" else "Waiting",
                color = fg,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
            )
        }
    }
}

@Composable
fun ConnectionCard(
    uiState: LinkUiState,
    onScanQr: () -> Unit,
    onPasteLink: () -> Unit,
    onUnpair: () -> Unit,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(22.dp),
        colors = CardDefaults.cardColors(containerColor = ValtroColors.SurfaceLow),
        border = BorderStroke(1.dp, ValtroColors.Outline.copy(alpha = 0.6f)),
    ) {
        Column(modifier = Modifier.padding(18.dp)) {
            Text(
                text = uiState.pcName ?: uiState.discovered?.pcName ?: "No PC Paired",
                fontSize = 18.sp,
                fontWeight = FontWeight.Bold,
                color = ValtroColors.OnSurface,
            )
            Spacer(modifier = Modifier.height(4.dp))
            val sub = when {
                uiState.connected -> "${uiState.pcIp ?: ""} • Encrypted LAN Link"
                uiState.pcName != null -> uiState.status
                uiState.discovered != null -> "Found ${uiState.discovered.pcName} (${uiState.discovered.ip}) on Wi-Fi"
                else -> uiState.status
            }
            Text(sub, fontSize = 13.sp, color = ValtroColors.OnSurfaceVariant)
            Spacer(modifier = Modifier.height(14.dp))
            Button(
                onClick = onScanQr,
                modifier = Modifier.fillMaxWidth().height(48.dp),
                shape = RoundedCornerShape(14.dp),
                colors = ButtonDefaults.buttonColors(containerColor = ValtroColors.Primary),
            ) {
                QrIcon(Color.White, 18.dp)
                Spacer(modifier = Modifier.width(8.dp))
                Text(
                    text = if (uiState.connected) "Pair Another PC" else "Scan Valtro QR Code",
                    fontWeight = FontWeight.SemiBold,
                )
            }
            Spacer(modifier = Modifier.height(8.dp))
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(
                    onClick = onPasteLink,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(12.dp),
                ) { Text("Paste Link", fontSize = 12.sp) }
                if (uiState.pcName != null) {
                    OutlinedButton(
                        onClick = onUnpair,
                        modifier = Modifier.weight(1f),
                        shape = RoundedCornerShape(12.dp),
                    ) { Text("Unpair PC", fontSize = 12.sp) }
                }
            }
        }
    }
}

@Composable
fun ActionTile(
    modifier: Modifier = Modifier,
    title: String,
    subtitle: String,
    accent: Color,
    icon: @Composable () -> Unit,
    onClick: () -> Unit,
) {
    Card(
        modifier = modifier.clickable(onClick = onClick),
        shape = RoundedCornerShape(18.dp),
        colors = CardDefaults.cardColors(containerColor = ValtroColors.SurfaceCard),
        border = BorderStroke(1.dp, ValtroColors.Outline.copy(alpha = 0.55f)),
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Surface(
                modifier = Modifier.size(38.dp),
                shape = RoundedCornerShape(11.dp),
                color = accent.copy(alpha = 0.12f),
            ) {
                Box(contentAlignment = Alignment.Center) { icon() }
            }
            Spacer(modifier = Modifier.height(10.dp))
            Text(title, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = ValtroColors.OnSurface)
            Spacer(modifier = Modifier.height(2.dp))
            Text(subtitle, fontSize = 11.sp, color = ValtroColors.OnSurfaceVariant, maxLines = 1)
        }
    }
}

@Composable
fun TransferProgressCard(t: TransferProgress) {
    val pct = if (t.total > 0L) ((t.done * 100L) / t.total).coerceIn(0L, 100L) else 0L
    val frac = if (t.total > 0L) (t.done.toFloat() / t.total.toFloat()).coerceIn(0f, 1f) else 0f
    val verb = if (t.sending) "Sending" else "Receiving"
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(18.dp),
        colors = CardDefaults.cardColors(containerColor = ValtroColors.SurfaceLow),
        border = BorderStroke(1.dp, ValtroColors.Primary.copy(alpha = 0.28f)),
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text("$verb ${t.name}", fontSize = 13.sp, fontWeight = FontWeight.SemiBold, color = ValtroColors.OnSurface)
                Text("$pct%", fontSize = 13.sp, fontWeight = FontWeight.Bold, color = ValtroColors.Primary)
            }
            Spacer(modifier = Modifier.height(8.dp))
            LinearProgressIndicator(
                progress = { frac },
                modifier = Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(999.dp)),
                color = ValtroColors.Primary,
                trackColor = ValtroColors.SurfaceVariant,
            )
        }
    }
}

@Composable
fun UpdateBannerCard(
    update: AppUpdate,
    onInstall: () -> Unit,
    onDismiss: () -> Unit,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(18.dp),
        colors = CardDefaults.cardColors(containerColor = Color(0xFF10223E)),
        border = BorderStroke(1.dp, ValtroColors.Primary.copy(alpha = 0.45f)),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text("Update Available · ${update.tag}", fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = ValtroColors.OnSurface)
                Spacer(modifier = Modifier.height(2.dp))
                Text("Tap to download signed Valtro APK", fontSize = 11.5.sp, color = ValtroColors.OnSurfaceVariant)
            }
            Spacer(modifier = Modifier.width(8.dp))
            Button(
                onClick = onInstall,
                shape = RoundedCornerShape(10.dp),
                colors = ButtonDefaults.buttonColors(containerColor = ValtroColors.Primary),
            ) {
                Text("Update APK", fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            }
            Spacer(modifier = Modifier.width(4.dp))
            Text(
                "×",
                fontSize = 18.sp,
                color = ValtroColors.OnSurfaceVariant,
                modifier = Modifier.clickable(onClick = onDismiss).padding(horizontal = 6.dp, vertical = 2.dp),
            )
        }
    }
}
