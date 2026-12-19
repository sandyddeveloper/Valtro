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
import androidx.compose.foundation.layout.heightIn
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun FrostedCard(modifier: Modifier = Modifier, corner: Int = 24, content: @Composable ColumnScope.() -> Unit) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(corner.dp),
        color = ValtroColors.CardWhite,
        border = BorderStroke(1.dp, ValtroColors.OutlineVariant),
        shadowElevation = 2.dp
    ) {
        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp), content = content)
    }
}

@Composable
fun StitchHeader(connected: Boolean, onToggleManual: () -> Unit) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Box(
                Modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(ValtroColors.Primary),
                contentAlignment = Alignment.Center
            ) {
                Image(painter = painterResource(id = R.drawable.ic_launcher_foreground), contentDescription = "Valtro", modifier = Modifier.size(32.dp))
            }
            Column {
                Text("Valtro", color = ValtroColors.OnSurface, fontSize = 22.sp, fontWeight = FontWeight.Bold, lineHeight = 24.sp)
                Text("Phone Companion", color = ValtroColors.OnSurfaceVariant, fontSize = 11.5.sp, fontWeight = FontWeight.Medium)
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val pillBg = if (connected) ValtroColors.SecondaryContainer else ValtroColors.SurfaceContainer
            val pillFg = if (connected) ValtroColors.OnSecondaryContainer else ValtroColors.OnSurfaceVariant
            val dotColor = if (connected) ValtroColors.Secondary else Color(0xFFD97706)
            Surface(shape = RoundedCornerShape(99.dp), color = pillBg) {
                Row(Modifier.padding(horizontal = 10.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Box(Modifier.size(7.dp).clip(CircleShape).background(dotColor))
                    Text(if (connected) "Wi-Fi Ready" else "Not Paired", color = pillFg, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold)
                }
            }
            Surface(
                modifier = Modifier.size(38.dp).clip(CircleShape).clickable(onClick = onToggleManual),
                shape = CircleShape,
                color = ValtroColors.CardWhite,
                border = BorderStroke(1.dp, ValtroColors.OutlineVariant)
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Text("•••", color = ValtroColors.OnSurface, fontSize = 13.sp, fontWeight = FontWeight.Bold)
                }
            }
        }
    }
}

@Composable
fun StitchActionTile(
    title: String,
    subtitle: String,
    badgeBg: Color,
    badgeFg: Color,
    iconLabel: String,
    trailing: String? = null,
    dot: Boolean = false,
    modifier: Modifier = Modifier,
    onClick: () -> Unit
) {
    Surface(
        modifier = modifier.heightIn(min = 128.dp).clip(RoundedCornerShape(22.dp)).clickable(onClick = onClick),
        shape = RoundedCornerShape(22.dp),
        color = ValtroColors.CardWhite,
        border = BorderStroke(1.dp, ValtroColors.OutlineVariant),
        shadowElevation = 1.dp
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.SpaceBetween) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(42.dp).clip(RoundedCornerShape(12.dp)).background(badgeBg), contentAlignment = Alignment.Center) {
                    Text(iconLabel, color = badgeFg, fontSize = 14.sp, fontWeight = FontWeight.Bold)
                }
                if (trailing != null) {
                    Text(trailing, color = ValtroColors.OnSurfaceVariant, fontSize = 11.5.sp, fontFamily = FontFamily.Monospace)
                } else if (dot) {
                    Box(Modifier.size(10.dp).clip(CircleShape).background(ValtroColors.Secondary))
                }
            }
            Column(verticalArrangement = Arrangement.spacedBy(2.dp), modifier = Modifier.padding(top = 18.dp)) {
                Text(title, color = ValtroColors.OnSurface, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                Text(subtitle, color = ValtroColors.OnSurfaceVariant, fontSize = 12.5.sp)
            }
        }
    }
}
