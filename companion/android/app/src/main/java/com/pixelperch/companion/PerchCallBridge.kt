package com.pixelperch.companion

import android.annotation.SuppressLint
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.telecom.TelecomManager
import android.telephony.PhoneStateListener
import android.telephony.TelephonyCallback
import android.telephony.TelephonyManager
import androidx.annotation.RequiresApi

/**
 * Monitors incoming/active call state over Wi-Fi and dispatches Answer/Decline/Dial commands.
 * Actual voice audio routes seamlessly through Windows Bluetooth HFP when paired.
 */
object PerchCallBridge {
    private var lastPhase = "idle"

    fun register(ctx: Context) {
        val tm = ctx.getSystemService(Context.TELEPHONY_SERVICE) as? TelephonyManager ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            registerModern(ctx, tm)
        } else {
            @Suppress("DEPRECATION")
            runCatching {
                tm.listen(object : PhoneStateListener() {
                    @Deprecated("Deprecated in Java")
                    override fun onCallStateChanged(state: Int, phoneNumber: String?) {
                        emit(state, phoneNumber.orEmpty())
                    }
                }, PhoneStateListener.LISTEN_CALL_STATE)
            }
        }
    }

    @RequiresApi(Build.VERSION_CODES.S)
    private fun registerModern(ctx: Context, tm: TelephonyManager) {
        runCatching {
            tm.registerTelephonyCallback(ctx.mainExecutor, object : TelephonyCallback(), TelephonyCallback.CallStateListener {
                override fun onCallStateChanged(state: Int) {
                    emit(state, "")
                }
            })
        }
    }

    private fun emit(state: Int, number: String) {
        val phase = when (state) {
            TelephonyManager.CALL_STATE_RINGING -> "ringing"
            TelephonyManager.CALL_STATE_OFFHOOK -> "active"
            else -> "idle"
        }
        if (phase != lastPhase) {
            lastPhase = phase
            PerchLanService.push(PerchProtocol.callState("call-live", number.ifEmpty { "Incoming Call" }, number, phase))
        }
    }

    @SuppressLint("MissingPermission")
    fun handleCommand(ctx: Context, action: String) {
        val telecom = ctx.getSystemService(Context.TELECOM_SERVICE) as? TelecomManager ?: return
        runCatching {
            when (action) {
                "answer" -> @Suppress("DEPRECATION") telecom.acceptRingingCall()
                "decline", "hang_up" -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) telecom.endCall()
            }
        }
    }

    @SuppressLint("MissingPermission")
    fun dial(ctx: Context, number: String) {
        val clean = number.trim()
        if (clean.isEmpty()) return
        val uri = Uri.parse("tel:$clean")
        val act = Intent.ACTION_CALL
        val callIntent = Intent(act, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val fallback = Intent(Intent.ACTION_DIAL, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        runCatching { ctx.startActivity(callIntent) }.onFailure { runCatching { ctx.startActivity(fallback) } }
    }
}
