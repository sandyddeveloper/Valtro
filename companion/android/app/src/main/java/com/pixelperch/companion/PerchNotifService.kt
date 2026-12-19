package com.pixelperch.companion

import android.app.Notification
import android.app.RemoteInput
import android.content.Intent
import android.os.Bundle
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import java.util.concurrent.ConcurrentHashMap

class PerchNotifService : NotificationListenerService() {
    companion object {
        @Volatile var instance: PerchNotifService? = null
        private val replyActions = ConcurrentHashMap<String, Notification.Action>()

        fun sendInlineReply(notifId: String, text: String): Boolean {
            val act = replyActions[notifId] ?: return false
            val ri = act.remoteInputs?.firstOrNull() ?: return false
            val intent = Intent()
            val bundle = Bundle().apply { putCharSequence(ri.resultKey, text) }
            RemoteInput.addResultsToIntent(arrayOf(ri), intent, bundle)
            return runCatching { act.actionIntent.send(instance, 0, intent); true }.getOrDefault(false)
        }

        fun dismissNotif(notifId: String) {
            replyActions.remove(notifId)
            runCatching { instance?.cancelNotification(notifId) }
        }
    }

    override fun onListenerConnected() {
        instance = this
    }

    override fun onListenerDisconnected() {
        instance = null
    }

    override fun onNotificationPosted(sbn: StatusBarNotification) {
        if (sbn.isOngoing || sbn.packageName == packageName) return
        val n = sbn.notification ?: return
        val extras = n.extras ?: Bundle.EMPTY
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString()?.trim().orEmpty()
        val body = extras.getCharSequence(Notification.EXTRA_TEXT)?.toString()?.trim().orEmpty()
        if (title.isEmpty() && body.isEmpty()) return

        val appLabel = runCatching {
            val ai = packageManager.getApplicationInfo(sbn.packageName, 0)
            packageManager.getApplicationLabel(ai).toString()
        }.getOrDefault(sbn.packageName)

        val reply = n.actions?.firstOrNull { !it.remoteInputs.isNullOrEmpty() }
        if (reply != null) replyActions[sbn.key] = reply else replyActions.remove(sbn.key)
        PerchLanService.push(PerchProtocol.notif(sbn.key, appLabel, sbn.packageName, title, body, reply != null))
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification) {
        replyActions.remove(sbn.key)
        PerchLanService.push(org.json.JSONObject().put("type", "notif_removed").put("id", sbn.key))
    }
}
