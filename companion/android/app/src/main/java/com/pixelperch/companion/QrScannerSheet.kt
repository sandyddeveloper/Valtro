package com.pixelperch.companion

import android.util.Size
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.concurrent.Executors

@Composable
fun QrScannerSheet(onScanned: (String) -> Unit, onClose: () -> Unit) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val executor = remember { Executors.newSingleThreadExecutor() }
    val reader = remember {
        QRCodeReader().apply { }
    }
    var hintText by remember { mutableStateOf("Hold steady over Valtro App QR...") }
    DisposableEffect(Unit) { onDispose { executor.shutdown() } }

    Box(Modifier.fillMaxSize().background(Color(0xFF070910))) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                val previewView = PreviewView(ctx)
                val mainExec = ContextCompat.getMainExecutor(ctx)
                val future = ProcessCameraProvider.getInstance(ctx)
                future.addListener({
                    val provider = future.get()
                    val preview = Preview.Builder().build().apply { setSurfaceProvider(previewView.surfaceProvider) }
                    val analysis = ImageAnalysis.Builder()
                        .setTargetResolution(Size(1280, 720))
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .build()
                    var handled = false
                    val hints = mapOf(DecodeHintType.TRY_HARDER to true)
                    analysis.setAnalyzer(executor) { proxy ->
                        try {
                            if (!handled && proxy.planes.isNotEmpty()) {
                                val plane = proxy.planes[0]
                                val buf = plane.buffer
                                val rem = buf.remaining()
                                val bytes = ByteArray(maxOf(rem, plane.rowStride * proxy.height))
                                buf.get(bytes, 0, rem)
                                val src = PlanarYUVLuminanceSource(
                                    bytes, plane.rowStride, proxy.height,
                                    0, 0, proxy.width, proxy.height, false
                                )
                                val bitmap = BinaryBitmap(HybridBinarizer(src))
                                val text = reader.decode(bitmap, hints).text
                                if (text.startsWith("perch://pair")) {
                                    handled = true
                                    mainExec.execute { onScanned(text) }
                                } else {
                                    mainExec.execute { hintText = "Not an App QR — switch PC to App QR" }
                                }
                            }
                        } catch (_: Exception) {
                            reader.reset()
                        } finally {
                            proxy.close()
                        }
                    }
                    provider.unbindAll()
                    provider.bindToLifecycle(lifecycleOwner, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
                }, mainExec)
                previewView
            }
        )

        Canvas(Modifier.size(240.dp).align(Alignment.Center)) {
            val len = 36.dp.toPx()
            val sw = 4.dp.toPx()
            val c = Color(0xFF22D3EE)
            drawLine(c, Offset(0f, 0f), Offset(len, 0f), sw)
            drawLine(c, Offset(0f, 0f), Offset(0f, len), sw)
            drawLine(c, Offset(size.width, 0f), Offset(size.width - len, 0f), sw)
            drawLine(c, Offset(size.width, 0f), Offset(size.width, len), sw)
            drawLine(c, Offset(0f, size.height), Offset(len, size.height), sw)
            drawLine(c, Offset(0f, size.height), Offset(0f, size.height - len), sw)
            drawLine(c, Offset(size.width, size.height), Offset(size.width - len, size.height), sw)
            drawLine(c, Offset(size.width, size.height), Offset(size.width, size.height - len), sw)
        }

        Column(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().background(Color(0xCC0B0D14)).padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp)
        ) {
            Text(hintText, color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 14.5.sp)
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
                Button(
                    onClick = onClose,
                    shape = RoundedCornerShape(99.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = Color(0xFF1E2438), contentColor = Color.White)
                ) { Text("Cancel") }
            }
        }
    }
}
