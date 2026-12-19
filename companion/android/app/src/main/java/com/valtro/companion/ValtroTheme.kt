package com.valtro.companion

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

object ValtroColors {
    val Background = Color(0xFFFAF8FF)
    val SurfaceLow = Color(0xFFF3F2FE)
    val SurfaceCard = Color(0xFFFFFFFF)
    val SurfaceVariant = Color(0xFFE0E1F4)
    val Primary = Color(0xFF0037B0)
    val PrimaryContainer = Color(0xFF0D47A1)
    val Secondary = Color(0xFF006A61)
    val SecondaryMint = Color(0xFF86F2E4)
    val OnSurface = Color(0xFF1A1B23)
    val OnSurfaceVariant = Color(0xFF434655)
    val Outline = Color(0xFFC4C5D7)
    val SuccessBg = Color(0xFFE0F7F4)
    val SuccessText = Color(0xFF005B52)
    val WarningBg = Color(0xFFFFF4E5)
    val WarningText = Color(0xFF7A4100)
}

private val LightScheme = lightColorScheme(
    primary = ValtroColors.Primary,
    onPrimary = Color.White,
    primaryContainer = ValtroColors.PrimaryContainer,
    secondary = ValtroColors.Secondary,
    onSecondary = Color.White,
    secondaryContainer = ValtroColors.SecondaryMint,
    background = ValtroColors.Background,
    onBackground = ValtroColors.OnSurface,
    surface = ValtroColors.SurfaceCard,
    onSurface = ValtroColors.OnSurface,
    surfaceVariant = ValtroColors.SurfaceLow,
    onSurfaceVariant = ValtroColors.OnSurfaceVariant,
    outline = ValtroColors.Outline,
)

private val ValtroTypography = Typography(
    headlineLarge = TextStyle(fontSize = 28.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp),
    titleLarge = TextStyle(fontSize = 20.sp, fontWeight = FontWeight.Bold),
    titleMedium = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.SemiBold),
    bodyMedium = TextStyle(fontSize = 14.sp, lineHeight = 20.sp),
    labelMedium = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Medium),
)

@Composable
fun ValtroTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = LightScheme,
        typography = ValtroTypography,
        content = content,
    )
}
