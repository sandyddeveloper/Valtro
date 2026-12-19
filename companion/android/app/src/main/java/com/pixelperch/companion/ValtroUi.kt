package com.pixelperch.companion

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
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

object ValtroColors {
    val BgTop = Color(0xFF070910)
    val BgBottom = Color(0xFF0F1526)
    val Card = Color(0xFF121728)
    val CardBorder = Color(0xFF252D47)
    val Cyan = Color(0xFF22D3EE)
    val Indigo = Color(0xFF6366F1)
    val Green = Color(0xFF34D399)
    val Text = Color(0xFFF8FAFC)
    val Subtext = Color(0xFF94A3B8)
    val BgBrush = Brush.verticalGradient(listOf(BgTop, BgBottom))
}

@Composable
fun GlassCard(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(20.dp),
        color = ValtroColors.Card,
        border = BorderStroke(1.dp, ValtroColors.CardBorder),
    ) {
        Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(12.dp), content = content)
    }
}

@Composable
fun ValtroHeader(connected: Boolean, pcName: String?) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(
                modifier = Modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(Color(0xFF0B0D14)),
                contentAlignment = Alignment.Center
            ) {
                Image(
                    painter = painterResource(id = R.drawable.ic_launcher_foreground),
                    contentDescription = "Valtro",
                    modifier = Modifier.size(36.dp)
                )
            }
            Column {
                Text("Valtro Mobile", color = ValtroColors.Text, fontSize = 19.sp, fontWeight = FontWeight.Bold)
                Text(pcName ?: "Windows 11 Companion", color = ValtroColors.Subtext, fontSize = 12.5.sp)
            }
        }
        val dot = if (connected) ValtroColors.Green else Color(0xFFF59E0B)
        val label = if (connected) "Connected" else "Ready to Pair"
        Surface(
            shape = RoundedCornerShape(99.dp),
            color = dot.copy(alpha = 0.14f),
            border = BorderStroke(1.dp, dot.copy(alpha = 0.35f))
        ) {
            Row(Modifier.padding(horizontal = 11.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Box(Modifier.size(7.dp).clip(CircleShape).background(dot))
                Text(label, color = dot, fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

@Composable
fun ActionTile(title: String, subtitle: String, accent: Color, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Surface(
        modifier = modifier.clip(RoundedCornerShape(16.dp)).clickable(onClick = onClick),
        shape = RoundedCornerShape(16.dp),
        color = Color(0xFF171E33),
        border = BorderStroke(1.dp, ValtroColors.CardBorder),
    ) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Box(Modifier.size(10.dp).clip(CircleShape).background(accent))
            Text(title, color = ValtroColors.Text, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            Text(subtitle, color = ValtroColors.Subtext, fontSize = 12.sp, lineHeight = 15.sp)
        }
    }
}
