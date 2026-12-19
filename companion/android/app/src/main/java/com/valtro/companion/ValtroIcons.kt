package com.valtro.companion

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

@Composable
fun QrIcon(tint: Color, size: Dp = 20.dp) {
    Canvas(modifier = Modifier.size(size)) {
        val s = this.size.minDimension
        val st = Stroke(width = s * 0.1f, cap = StrokeCap.Round)
        val box = s * 0.32f
        drawRoundRect(tint, Offset(s * 0.08f, s * 0.08f), Size(box, box), CornerRadius(s * 0.05f), style = st)
        drawRoundRect(tint, Offset(s * 0.60f, s * 0.08f), Size(box, box), CornerRadius(s * 0.05f), style = st)
        drawRoundRect(tint, Offset(s * 0.08f, s * 0.60f), Size(box, box), CornerRadius(s * 0.05f), style = st)
        drawRect(tint, Offset(s * 0.62f, s * 0.62f), Size(s * 0.13f, s * 0.13f))
        drawRect(tint, Offset(s * 0.79f, s * 0.79f), Size(s * 0.13f, s * 0.13f))
    }
}

@Composable
fun UploadIcon(tint: Color, size: Dp = 22.dp) {
    Canvas(modifier = Modifier.size(size)) {
        val s = this.size.minDimension
        val w = s * 0.11f
        val cx = s * 0.5f
        drawLine(tint, Offset(cx, s * 0.16f), Offset(cx, s * 0.68f), w, StrokeCap.Round)
        drawLine(tint, Offset(cx, s * 0.16f), Offset(s * 0.30f, s * 0.36f), w, StrokeCap.Round)
        drawLine(tint, Offset(cx, s * 0.16f), Offset(s * 0.70f, s * 0.36f), w, StrokeCap.Round)
        drawLine(tint, Offset(s * 0.20f, s * 0.84f), Offset(s * 0.80f, s * 0.84f), w, StrokeCap.Round)
    }
}

@Composable
fun FolderIcon(tint: Color, size: Dp = 22.dp) {
    Canvas(modifier = Modifier.size(size)) {
        val s = this.size.minDimension
        val st = Stroke(width = s * 0.1f, cap = StrokeCap.Round)
        drawRoundRect(
            color = tint,
            topLeft = Offset(s * 0.10f, s * 0.26f),
            size = Size(s * 0.80f, s * 0.56f),
            cornerRadius = CornerRadius(s * 0.10f),
            style = st,
        )
        drawLine(tint, Offset(s * 0.14f, s * 0.26f), Offset(s * 0.42f, s * 0.26f), s * 0.12f, StrokeCap.Round)
    }
}

@Composable
fun ClipboardIcon(tint: Color, size: Dp = 22.dp) {
    Canvas(modifier = Modifier.size(size)) {
        val s = this.size.minDimension
        val st = Stroke(width = s * 0.1f, cap = StrokeCap.Round)
        drawRoundRect(
            color = tint,
            topLeft = Offset(s * 0.20f, s * 0.18f),
            size = Size(s * 0.60f, s * 0.70f),
            cornerRadius = CornerRadius(s * 0.10f),
            style = st,
        )
        drawRoundRect(
            color = tint,
            topLeft = Offset(s * 0.36f, s * 0.10f),
            size = Size(s * 0.28f, s * 0.14f),
            cornerRadius = CornerRadius(s * 0.05f),
        )
    }
}

@Composable
fun BluetoothIcon(tint: Color, size: Dp = 22.dp) {
    Canvas(modifier = Modifier.size(size)) {
        val s = this.size.minDimension
        val w = s * 0.1f
        val cx = s * 0.5f
        drawLine(tint, Offset(cx, s * 0.12f), Offset(cx, s * 0.88f), w, StrokeCap.Round)
        drawLine(tint, Offset(cx, s * 0.12f), Offset(s * 0.74f, s * 0.32f), w, StrokeCap.Round)
        drawLine(tint, Offset(s * 0.74f, s * 0.32f), Offset(s * 0.26f, s * 0.68f), w, StrokeCap.Round)
        drawLine(tint, Offset(cx, s * 0.88f), Offset(s * 0.74f, s * 0.68f), w, StrokeCap.Round)
        drawLine(tint, Offset(s * 0.74f, s * 0.68f), Offset(s * 0.26f, s * 0.32f), w, StrokeCap.Round)
    }
}
