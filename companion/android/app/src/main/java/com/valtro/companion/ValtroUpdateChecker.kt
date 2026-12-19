package com.valtro.companion

import android.content.Context
import android.os.Build
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.text.SimpleDateFormat
import java.util.Locale
import java.util.TimeZone

data class AppUpdate(
    val tag: String,
    val assetUrl: String,
    val updatedAt: String,
)

object ValtroUpdateChecker {
    private const val API_LATEST = "https://api.github.com/repos/sandyddeveloper/Valtro/releases/latest"
    private const val PREFS = "valtro_companion"
    private const val KEY_DISMISSED = "dismissed_apk_ts"

    fun checkAsync(ctx: Context, onResult: (AppUpdate?) -> Unit) {
        val appCtx = ctx.applicationContext
        Thread {
            val found = runCatching { fetchUpdate(appCtx) }.getOrNull()
            onResult(found)
        }.start()
    }

    fun dismiss(ctx: Context, updatedAt: String) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_DISMISSED, updatedAt)
            .apply()
    }

    private fun fetchUpdate(ctx: Context): AppUpdate? {
        val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val dismissedTs = prefs.getString(KEY_DISMISSED, "") ?: ""
        val pkg = if (Build.VERSION.SDK_INT >= 33) {
            ctx.packageManager.getPackageInfo(ctx.packageName, android.content.pm.PackageManager.PackageInfoFlags.of(0L))
        } else {
            @Suppress("DEPRECATION")
            ctx.packageManager.getPackageInfo(ctx.packageName, 0)
        }
        val currentVersion = pkg.versionName.orEmpty()
        val installedMs = pkg.lastUpdateTime

        val conn = (URL(API_LATEST).openConnection() as HttpURLConnection).apply {
            connectTimeout = 4500
            readTimeout = 4500
            setRequestProperty("Accept", "application/vnd.github+json")
            setRequestProperty("User-Agent", "Valtro-Mobile")
        }
        if (conn.responseCode !in 200..299) return null
        val body = conn.inputStream.bufferedReader().use { it.readText() }
        val json = JSONObject(body)
        val tag = json.optString("tag_name").takeIf { it.isNotBlank() } ?: return null
        val assets = json.optJSONArray("assets") ?: return null
        var apkUrl: String? = null
        var updatedAt = ""
        for (i in 0 until assets.length()) {
            val a = assets.optJSONObject(i) ?: continue
            if (a.optString("name").equals("Valtro-Companion.apk", ignoreCase = true)) {
                apkUrl = a.optString("browser_download_url").takeIf { it.startsWith("https://") }
                updatedAt = a.optString("updated_at")
                break
            }
        }
        val url = apkUrl ?: return null
        if (updatedAt.isNotBlank() && updatedAt == dismissedTs) return null

        val newerSemver = compareSemver(tag, currentVersion) > 0
        val sameTagNewerAsset = compareSemver(tag, currentVersion) == 0 && parseIsoMs(updatedAt) > installedMs + 120_000L
        return if (newerSemver || sameTagNewerAsset) AppUpdate(tag, url, updatedAt) else null
    }

    private fun parseIsoMs(iso: String): Long {
        if (iso.isBlank()) return 0L
        return runCatching {
            val fmt = SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss'Z'", Locale.US).apply {
                timeZone = TimeZone.getTimeZone("UTC")
            }
            fmt.parse(iso)?.time ?: 0L
        }.getOrDefault(0L)
    }

    private fun compareSemver(a: String, b: String): Int {
        val pa = a.trim().removePrefix("v").split('.').map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
        val pb = b.trim().removePrefix("v").split('.').map { it.takeWhile(Char::isDigit).toIntOrNull() ?: 0 }
        for (i in 0 until maxOf(pa.size, pb.size)) {
            val va = pa.getOrElse(i) { 0 }
            val vb = pb.getOrElse(i) { 0 }
            if (va != vb) return va.compareTo(vb)
        }
        return 0
    }
}
