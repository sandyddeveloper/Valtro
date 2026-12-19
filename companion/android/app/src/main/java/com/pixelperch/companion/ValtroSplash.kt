package com.pixelperch.companion

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun ValtroSplashScreen() {
    var progress by remember { mutableFloatStateOf(0.15f) }
    LaunchedEffect(Unit) { progress = 0.85f }
    val animProgress by animateFloatAsState(targetValue = progress, animationSpec = tween(900), label = "splash")

    Box(Modifier.fillMaxSize().background(ValtroColors.BgGradient).statusBarsPadding().navigationBarsPadding()) {
        Column(
            Modifier.fillMaxSize().padding(horizontal = 24.dp, vertical = 32.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.SpaceBetween
        ) {
            Spacer(Modifier.height(40.dp))

            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(24.dp)) {
                Surface(
                    shape = RoundedCornerShape(24.dp),
                    color = ValtroColors.CardWhite,
                    border = BorderStroke(1.dp, ValtroColors.OutlineVariant),
                    shadowElevation = 2.dp
                ) {
                    Box(Modifier.padding(24.dp)) {
                        Box(
                            Modifier.size(80.dp).clip(RoundedCornerShape(16.dp)).background(ValtroColors.Primary),
                            contentAlignment = Alignment.Center
                        ) {
                            Image(
                                painter = painterResource(id = R.drawable.ic_launcher_foreground),
                                contentDescription = "Valtro",
                                modifier = Modifier.size(64.dp)
                            )
                        }
                    }
                }
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Valtro", color = ValtroColors.OnSurface, fontSize = 32.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp)
                    Text("Phone-to-PC continuity over local Wi-Fi", color = ValtroColors.OnSurfaceVariant, fontSize = 14.sp)
                }
            }

            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp), modifier = Modifier.padding(bottom = 12.dp)) {
                Surface(
                    shape = RoundedCornerShape(99.dp),
                    color = ValtroColors.CardWhite,
                    border = BorderStroke(1.dp, ValtroColors.OutlineVariant)
                ) {
                    Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Box(Modifier.size(8.dp).clip(CircleShape).background(ValtroColors.Secondary))
                        Text("Initializing Wi-Fi bridge", color = ValtroColors.OnSurfaceVariant, fontSize = 12.sp, fontWeight = FontWeight.Medium)
                    }
                }
                Box(Modifier.size(width = 128.dp, height = 4.dp).clip(RoundedCornerShape(99.dp)).background(ValtroColors.SurfaceHighest)) {
                    Box(Modifier.fillMaxWidth(animProgress).fillMaxHeight().clip(RoundedCornerShape(99.dp)).background(ValtroColors.Primary))
                }
                Text("v1.3.0 · Local Bridge", color = ValtroColors.OnSurfaceVariant, fontSize = 11.5.sp, fontFamily = FontFamily.Monospace)
            }
        }
    }
}
