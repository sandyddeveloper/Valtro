package com.valtro.companion

import android.util.Log
import android.view.MotionEvent
import androidx.annotation.OptIn
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.ExperimentalGetImage
import androidx.camera.core.FocusMeteringAction
import androidx.camera.core.ImageAnalysis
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.mlkit.vision.barcode.BarcodeScannerOptions
import com.google.mlkit.vision.barcode.BarcodeScanning
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.common.InputImage
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

@OptIn(ExperimentalGetImage::class)
@Composable
fun ValtroQrScanner(
    onScanned: (String) -> Unit,
    onCancel: () -> Unit,
) {
    val lifecycleOwner = LocalLifecycleOwner.current
    val currentOnScanned by rememberUpdatedState(onScanned)
    val scanned = remember { AtomicBoolean(false) }
    val executor = remember { Executors.newSingleThreadExecutor() }
    var hintText by remember { mutableStateOf("Tap screen to focus on QR") }
    var loggedFrame by remember { mutableStateOf(false) }
    val scanner = remember {
        BarcodeScanning.getClient(
            BarcodeScannerOptions.Builder()
                .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
                .build(),
        )
    }

    DisposableEffect(Unit) {
        onDispose {
            scanner.close()
            executor.shutdown()
        }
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
                    analysis.setAnalyzer(executor) { imageProxy ->
                        if (!loggedFrame) {
                            loggedFrame = true
                            Log.i("ValtroQR", "Analyzer frame ${imageProxy.width}x${imageProxy.height} rot=${imageProxy.imageInfo.rotationDegrees}")
                        }
                        val mediaImage = imageProxy.image
                        if (mediaImage == null || scanned.get()) {
                            imageProxy.close()
                            return@setAnalyzer
                        }
                        val input = InputImage.fromMediaImage(mediaImage, imageProxy.imageInfo.rotationDegrees)
                        scanner.process(input)
                            .addOnSuccessListener { barcodes ->
                                val raw = barcodes.firstOrNull { !it.rawValue.isNullOrBlank() }?.rawValue ?: return@addOnSuccessListener
                                Log.i("ValtroQR", "Scanned: ${raw.take(32)}")
                                if (raw.startsWith("perch://") && scanned.compareAndSet(false, true)) {
                                    ContextCompat.getMainExecutor(ctx).execute { currentOnScanned(raw) }
                                } else if (!raw.startsWith("perch://")) {
                                    ContextCompat.getMainExecutor(ctx).execute {
                                        hintText = "Not a Valtro App QR — use Settings -> Phone -> Pair"
                                    }
                                }
                            }
                            .addOnFailureListener { e ->
                                Log.w("ValtroQR", "MLKit frame failed", e)
                            }
                            .addOnCompleteListener {
                                imageProxy.close()
                            }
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
