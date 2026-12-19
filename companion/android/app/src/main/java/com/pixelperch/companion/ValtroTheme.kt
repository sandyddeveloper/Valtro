package com.pixelperch.companion

import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color

object ValtroColors {
    val Primary = Color(0xFF0037B0)
    val PrimaryContainer = Color(0xFF1D4ED8)
    val OnPrimary = Color(0xFFFFFFFF)
    val Secondary = Color(0xFF006A61)
    val SecondaryContainer = Color(0xFF86F2E4)
    val OnSecondaryContainer = Color(0xFF005049)
    val Surface = Color(0xFFFAF8FF)
    val SurfaceLow = Color(0xFFF3F2FE)
    val SurfaceContainer = Color(0xFFEDEDF9)
    val SurfaceHighest = Color(0xFFE2E1ED)
    val SurfaceVariant = Color(0xFFE0E1F4)
    val CardWhite = Color(0xE6FFFFFF)
    val OnSurface = Color(0xFF1A1B23)
    val OnSurfaceVariant = Color(0xFF434655)
    val OutlineVariant = Color(0x80C4C5D7)
    val InverseSurface = Color(0xFF2E3039)
    val InverseOnSurface = Color(0xFFF0F0FB)
    val InversePrimary = Color(0xFFB7C4FF)

    val BgGradient = Brush.linearGradient(listOf(Surface, SurfaceLow, SurfaceVariant))
}
