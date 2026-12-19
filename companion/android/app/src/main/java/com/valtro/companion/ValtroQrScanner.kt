package com.valtro.companion

import android.util.Log
import android.view.MotionEvent
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.FocusMeteringAction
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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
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
import com.google.zxing.common.GlobalHistogramBinarizer
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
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
    var hintText by remember { mutableStateOf("Tap screen to focus on QR") }
    var loggedFrame by remember { mutableStateOf(false) }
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
                var boundCamera: Camera? = null
                val previewView = PreviewView(ctx).apply {
                    scaleType = PreviewView.ScaleType.FILL_CENTER
                    setOnTouchListener { v, event ->
                        if (event.action == MotionEvent.ACTION_UP) {
                            val pt = meteringPointFactory.createPoint(event.x, event.y)
                            val action = FocusMeteringAction.Builder(pt, FocusMeteringAction.FLAG_AF)
                                .setAutoCancelDuration(3, TimeUnit.SECONDS)
                                .build()
                            boundCamera?.cameraControl?.startFocusAndMetering(action)
                            v.performClick()
                        }
                        true
                    }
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
                        if (!loggedFrame) {
                            loggedFrame = true
                            Log.d("ValtroQR", "Analyzer frame ${image.width}x${image.height} rot=${image.imageInfo.rotationDegrees}")
                        }
                        decodeFrame(image, reader)?.let { text ->
                            Log.d("ValtroQR", "Decoded QR: ${text.take(32)}")
                            if (text.startsWith("perch://") && scanned.compareAndSet(false, true)) {
                                ContextCompat.getMainExecutor(ctx).execute { currentOnScanned(text) }
                            } else if (!text.startsWith("perch://")) {
                                ContextCompat.getMainExecutor(ctx).execute {
                                    hintText = "Not a Valtro App QR — use Settings -> Phone -> Pair"
                                }
                            }
                        }
                        image.close()
                    }
                    runCatching {
                        provider.unbindAll()
                        boundCamera = provider.bindToLifecycle(
                            lifecycleOwner,
                            CameraSelector.DEFAULT_BACK_CAMERA,
                            preview,
                            analysis,
                        )
                        val center = previewView.meteringPointFactory.createPoint(
                            previewView.width.coerceAtLeast(1) / 2f,
                            previewView.height.coerceAtLeast(1) / 2f,
                        )
                        val af = FocusMeteringAction.Builder(center, FocusMeteringAction.FLAG_AF)
                            .setAutoCancelDuration(4, TimeUnit.SECONDS)
                            .build()
                        boundCamera?.cameraControl?.startFocusAndMetering(af)
                    }.onFailure {
                        Log.e("ValtroQR", "Camera bind failed", it)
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
                text = hintText,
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
        drawLine(accent, Offset(0f, 0f), Offset(len, 0f), stroke, StrokeCap.Round)
        drawLine(accent, Offset(0f, 0f), Offset(0f, len), stroke, StrokeCap.Round)
        drawLine(accent, Offset(w, 0f), Offset(w - len, 0f), stroke, StrokeCap.Round)
        drawLine(accent, Offset(w, 0f), Offset(w, len), stroke, StrokeCap.Round)
        drawLine(accent, Offset(0f, h), Offset(len, h), stroke, StrokeCap.Round)
        drawLine(accent, Offset(0f, h), Offset(0f, h - len), stroke, StrokeCap.Round)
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

    val cropW = (w * 65) / 100
    val cropH = (h * 65) / 100
    val left = (w - cropW) / 2
    val top = (h - cropH) / 2

    val cropSrc = PlanarYUVLuminanceSource(data, rowStride, h, left, top, cropW, cropH, false)
    tryDecode(reader, cropSrc)?.let { return it }

    val fullSrc = PlanarYUVLuminanceSource(data, rowStride, h, 0, 0, w, h, false)
    return tryDecode(reader, fullSrc)
}

private fun tryDecode(reader: MultiFormatReader, src: PlanarYUVLuminanceSource): String? {
    val hybrid = runCatching {
        reader.decodeWithState(BinaryBitmap(HybridBinarizer(src))).text
    }.getOrNull()
    reader.reset()
    if (hybrid != null) return hybrid

    val global = runCatching {
        reader.decodeWithState(BinaryBitmap(GlobalHistogramBinarizer(src))).text
    }.getOrNull()
    reader.reset()
    return global
}
