package com.valtro.companion

import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioManager
import android.media.Ringtone
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.util.Log
import android.view.KeyEvent
import android.widget.Toast
import org.json.JSONObject

object ValtroRemoteActions {
    private val mainHandler = Handler(Looper.getMainLooper())
    @Volatile private var activeRingtone: Ringtone? = null

    fun handle(ctx: Context, msg: JSONObject, onActivity: (String) -> Unit) {
        when (msg.optString("type")) {
            "dial" -> openDialer(ctx, msg.optString("number"), onActivity)
            "open_url" -> openUrl(ctx, msg.optString("url"), onActivity)
            "clipboard_push" -> setClipboard(ctx, msg.optString("text"), onActivity)
            "remote_cmd" -> runCmd(ctx, msg.optString("cmd"), onActivity)
            "file_offer" -> {
                val name = msg.optString("name", "file")
                onActivity("PC sent file: $name")
            }
        }
    }

    private fun openDialer(ctx: Context, raw: String, onActivity: (String) -> Unit) {
        val clean = raw.trim().filter { it.isDigit() || it in "+*#-" }
        if (clean.isEmpty()) return
        runCatching {
            val i = Intent(Intent.ACTION_DIAL, Uri.parse("tel:$clean"))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            ctx.startActivity(i)
            onActivity("Dialing $clean")
        }.onFailure { Log.w("ValtroCmd", "dial failed", it) }
    }

    private fun openUrl(ctx: Context, raw: String, onActivity: (String) -> Unit) {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return
        val full = if (trimmed.startsWith("http://") || trimmed.startsWith("https://")) trimmed else "https://$trimmed"
        runCatching {
            val i = Intent(Intent.ACTION_VIEW, Uri.parse(full))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            ctx.startActivity(i)
            onActivity("Opened URL: ${full.take(40)}")
        }.onFailure { Log.w("ValtroCmd", "open_url failed", it) }
    }

    private fun setClipboard(ctx: Context, text: String, onActivity: (String) -> Unit) {
        if (text.isEmpty()) return
        mainHandler.post {
            runCatching {
                val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                cm?.setPrimaryClip(ClipData.newPlainText("Valtro PC", text))
                Toast.makeText(ctx, "PC Clipboard: ${text.take(40)}", Toast.LENGTH_SHORT).show()
            }
        }
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        val openCopy = PendingIntent.getActivity(
            ctx,
            103,
            Intent(ctx, MainActivity::class.java).putExtra("copy_text", text).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        nm?.notify(
            45,
            android.app.Notification.Builder(ctx, "valtro_link")
                .setContentTitle("Clipboard from PC")
                .setContentText(text.take(80))
                .setSmallIcon(android.R.drawable.ic_menu_edit)
                .setContentIntent(openCopy)
                .setAutoCancel(true)
                .build(),
        )
        onActivity("Clipboard from PC: ${text.take(32)}")
    }

    private fun runCmd(ctx: Context, cmd: String, onActivity: (String) -> Unit) {
        val am = ctx.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        when (cmd) {
            "play_pause" -> {
                mediaKey(am, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE)
                onActivity("Media: Play/Pause")
            }
            "next" -> {
                mediaKey(am, KeyEvent.KEYCODE_MEDIA_NEXT)
                onActivity("Media: Next Track")
            }
            "prev" -> {
                mediaKey(am, KeyEvent.KEYCODE_MEDIA_PREVIOUS)
                onActivity("Media: Previous Track")
            }
            "vol_up" -> {
                am?.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_RAISE, AudioManager.FLAG_SHOW_UI)
                onActivity("Volume Up")
            }
            "vol_down" -> {
                am?.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_LOWER, AudioManager.FLAG_SHOW_UI)
                onActivity("Volume Down")
            }
            "toggle_dnd" -> toggleSilent(ctx, am, onActivity)
            "find_phone" -> ringPhone(ctx, onActivity)
            "lock" -> mainHandler.post {
                Toast.makeText(ctx, "Screen lock requires Device Admin", Toast.LENGTH_SHORT).show()
            }
        }
    }

    private fun mediaKey(am: AudioManager?, keyCode: Int) {
        if (am == null) return
        am.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, keyCode))
        am.dispatchMediaKeyEvent(KeyEvent(KeyEvent.ACTION_UP, keyCode))
    }

    private fun toggleSilent(ctx: Context, am: AudioManager?, onActivity: (String) -> Unit) {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        if (nm != null && nm.isNotificationPolicyAccessGranted) {
            val next = if (nm.currentInterruptionFilter == NotificationManager.INTERRUPTION_FILTER_ALL) {
                NotificationManager.INTERRUPTION_FILTER_PRIORITY
            } else {
                NotificationManager.INTERRUPTION_FILTER_ALL
            }
            nm.setInterruptionFilter(next)
            onActivity(if (next == NotificationManager.INTERRUPTION_FILTER_ALL) "DND Off" else "DND On")
            return
        }
        runCatching {
            if (am != null) {
                val nextMode = if (am.ringerMode == AudioManager.RINGER_MODE_NORMAL) {
                    AudioManager.RINGER_MODE_VIBRATE
                } else {
                    AudioManager.RINGER_MODE_NORMAL
                }
                am.ringerMode = nextMode
                onActivity(if (nextMode == AudioManager.RINGER_MODE_VIBRATE) "Ringer: Vibrate" else "Ringer: Normal")
            }
        }.onFailure {
            am?.adjustStreamVolume(AudioManager.STREAM_MUSIC, AudioManager.ADJUST_TOGGLE_MUTE, AudioManager.FLAG_SHOW_UI)
            onActivity("Toggled Audio Mute")
        }
    }

    private fun ringPhone(ctx: Context, onActivity: (String) -> Unit) {
        mainHandler.post {
            runCatching { activeRingtone?.stop() }
            val uri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
                ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM)
            val rt = RingtoneManager.getRingtone(ctx, uri)
            rt?.audioAttributes = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_ALARM)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build()
            rt?.play()
            activeRingtone = rt
            vibrateOnce(ctx)
            Toast.makeText(ctx, "Find My Phone (Valtro PC)", Toast.LENGTH_LONG).show()
            postFindNotification(ctx)
            mainHandler.postDelayed({
                runCatching {
                    if (activeRingtone === rt) {
                        rt?.stop()
                        activeRingtone = null
                    }
                }
            }, 6000)
        }
        onActivity("Find My Phone triggered")
    }

    fun stopRinging() {
        runCatching {
            activeRingtone?.stop()
            activeRingtone = null
        }
    }

    private fun vibrateOnce(ctx: Context) {
        runCatching {
            val pattern = longArrayOf(0, 350, 200, 350, 200, 350)
            if (Build.VERSION.SDK_INT >= 31) {
                val vm = ctx.getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as? VibratorManager
                vm?.defaultVibrator?.vibrate(VibrationEffect.createWaveform(pattern, -1))
            } else {
                @Suppress("DEPRECATION")
                val v = ctx.getSystemService(Context.VIBRATOR_SERVICE) as? Vibrator
                v?.vibrate(VibrationEffect.createWaveform(pattern, -1))
            }
        }
    }

    private fun postFindNotification(ctx: Context) {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
        val openApp = PendingIntent.getActivity(
            ctx,
            101,
            Intent(ctx, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val n = android.app.Notification.Builder(ctx, "valtro_link")
            .setContentTitle("Valtro PC is ringing your phone")
            .setContentText("Tap to open Valtro Mobile")
            .setSmallIcon(android.R.drawable.ic_lock_idle_alarm)
            .setContentIntent(openApp)
            .setAutoCancel(true)
            .build()
        nm.notify(43, n)
    }
}
