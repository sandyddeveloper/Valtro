package com.valtro.companion

import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

@Composable
fun ValtroQrScanner(
    onScanned: (String) -> Unit,
    onCancel: () -> Unit,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val currentOnScanned by rememberUpdatedState(onScanned)
    val scanned = remember { AtomicBoolean(false) }
    val executor = remember { Executors.newSingleThreadExecutor() }
    val reader = remember {
        MultiFormatReader().apply {
            setHints(
                mapOf(
                    DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
                    DecodeHintType.TRY_HARDER to true,
                    DecodeHintType.ALSO_INVERTED to true,
                ),
            )
        }
    }

    DisposableEffect(Unit) {
        onDispose { executor.shutdown() }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color(0xFF0A0F1D)),
    ) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                val previewView = PreviewView(ctx).apply {
                    scaleType = PreviewView.ScaleType.FILL_CENTER
                }
                val future = ProcessCameraProvider.getInstance(ctx)
                future.addListener({
                    val provider = future.get()
                    val preview = Preview.Builder().build().also {
                        it.surfaceProvider = previewView.surfaceProvider
                    }
                    val resSelector = ResolutionSelector.Builder()
                        .setResolutionStrategy(
                            ResolutionStrategy(
                                android.util.Size(1280, 720),
                                ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER,
                            ),
                        )
                        .build()
                    val analysis = ImageAnalysis.Builder()
                        .setResolutionSelector(resSelector)
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .build()
                    analysis.setAnalyzer(executor) { image ->
                        decodeFrame(image, reader)?.let { text ->
                            if (text.startsWith("perch://") && scanned.compareAndSet(false, true)) {
                                ContextCompat.getMainExecutor(ctx).execute { currentOnScanned(text) }
                            }
                        }
                        image.close()
                    }
                    runCatching {
                        provider.unbindAll()
                        provider.bindToLifecycle(
                            lifecycleOwner,
                            CameraSelector.DEFAULT_BACK_CAMERA,
                            preview,
                            analysis,
                        )
                    }
                }, ContextCompat.getMainExecutor(ctx))
                previewView
            },
        )

        ScannerReticle(
            modifier = Modifier
                .size(256.dp)
                .align(Alignment.Center),
        )

        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .padding(bottom = 44.dp, start = 24.dp, end = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Text(
                text = "Point at Valtro App QR on your PC",
                color = Color.White,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = "Settings -> Phone -> Pair -> App QR",
                color = Color(0xFFB8C0D9),
                fontSize = 12.sp,
            )
            Spacer(modifier = Modifier.height(18.dp))
            Button(
                onClick = onCancel,
                shape = RoundedCornerShape(999.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = Color(0xFF1E263D),
                    contentColor = Color.White,
                ),
            ) {
                Text("Cancel", modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
            }
        }
    }
}

@Composable
private fun ScannerReticle(modifier: Modifier = Modifier) {
    Canvas(modifier = modifier) {
        val len = 34.dp.toPx()
        val stroke = 4.dp.toPx()
        val accent = Color(0xFF38BDF8)
        val w = size.width
        val h = size.height
        // Top-left
        drawLine(accent, Offset(0f, 0f), Offset(len, 0f), stroke, StrokeCap.Round)
        drawLine(accent, Offset(0f, 0f), Offset(0f, len), stroke, StrokeCap.Round)
        // Top-right
        drawLine(accent, Offset(w, 0f), Offset(w - len, 0f), stroke, StrokeCap.Round)
        drawLine(accent, Offset(w, 0f), Offset(w, len), stroke, StrokeCap.Round)
        // Bottom-left
        drawLine(accent, Offset(0f, h), Offset(len, h), stroke, StrokeCap.Round)
        drawLine(accent, Offset(0f, h), Offset(0f, h - len), stroke, StrokeCap.Round)
        // Bottom-right
        drawLine(accent, Offset(w, h), Offset(w - len, h), stroke, StrokeCap.Round)
        drawLine(accent, Offset(w, h), Offset(w, h - len), stroke, StrokeCap.Round)
    }
}

private fun decodeFrame(image: ImageProxy, reader: MultiFormatReader): String? {
    val plane = image.planes.firstOrNull() ?: return null
    val buf = plane.buffer
    val rem = buf.remaining()
    val w = image.width
    val h = image.height
    val rowStride = plane.rowStride
    if (w <= 0 || h <= 0 || rowStride < w) return null
    val data = ByteArray(maxOf(rem, rowStride * h))
    buf.get(data, 0, rem)

    val src = PlanarYUVLuminanceSource(data, rowStride, h, 0, 0, w, h, false)
    return runCatching {
        reader.decodeWithState(BinaryBitmap(HybridBinarizer(src))).text
    }.getOrNull().also {
        reader.reset()
    }
}
