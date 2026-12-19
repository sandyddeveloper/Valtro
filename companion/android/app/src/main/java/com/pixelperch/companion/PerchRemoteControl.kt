package com.pixelperch.companion

import android.app.NotificationManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.hardware.camera2.CameraManager
import android.media.AudioManager
import android.media.RingtoneManager
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.view.KeyEvent

object PerchRemoteControl {
    fun execute(ctx: Context, cmd: String) {
        val audio = ctx.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        when (cmd) {
            "play_pause" -> mediaKey(audio, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE)
            "next" -> mediaKey(audio, KeyEvent.KEYCODE_MEDIA_NEXT)
            "prev" -> mediaKey(audio, KeyEvent.KEYCODE_MEDIA_PREVIOUS)
            "vol_up" -> audio?.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_RAISE, AudioManager.FLAG_SHOW_UI)
            "vol_down" -> audio?.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_LOWER, AudioManager.FLAG_SHOW_UI)
            "toggle_dnd" -> toggleDnd(ctx)
            "find_phone" -> ringFindPhone(ctx)
        }
    }

    fun openUrl(ctx: Context, url: String) {
        val normalized = if (url.startsWith("http://") || url.startsWith("https://")) url else "https://$url"
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(normalized)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { ctx.startActivity(intent) }
    }

    fun setClipboard(ctx: Context, text: String) {
        Handler(Looper.getMainLooper()).post {
            val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            cm?.setPrimaryClip(ClipData.newPlainText("PixelPerch", text))
        }
    }

    private fun mediaKey(audio: AudioManager?, keyCode: Int) {
        audio ?: return
        audio.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, keyCode))
        audio.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_UP, keyCode))
    }

    private fun toggleDnd(ctx: Context) {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        if (!nm.isNotificationPolicyAccessGranted) return
        val cur = nm.currentInterruptionFilter
        nm.setInterruptionFilter(if (cur == NotificationManager.INTERRUPTION_FILTER_ALL) NotificationManager.INTERRUPTION_FILTER_PRIORITY else NotificationManager.INTERRUPTION_FILTER_ALL)
    }

    private fun ringFindPhone(ctx: Context) {
        val uri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM) ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
        val ring = RingtoneManager.getRingtone(ctx, uri)
        runCatching {
            ring?.play()
            val cam = ctx.getSystemService(Context.CAMERA_SERVICE) as? CameraManager
            cam?.cameraIdList?.firstOrNull()?.let { id -> cam.setTorchMode(id, true) }
            Handler(Looper.getMainLooper()).postDelayed({
                runCatching { ring?.stop() }
                runCatching { cam?.cameraIdList?.firstOrNull()?.let { id -> cam.setTorchMode(id, false) } }
            }, 5000)
        }
    }
}
