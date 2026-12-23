package io.ymusic.android

import android.content.Context
import android.content.SharedPreferences
import androidx.core.content.edit
import io.ymusic.settings.AppSettings
import io.ymusic.settings.StringBackedSettingsStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/** [io.ymusic.settings.SettingsStore] persisted in SharedPreferences. One per process: see [open]. */
class PrefsSettingsStore private constructor(
    private val prefs: SharedPreferences,
    private val deviceLocalPrefs: SharedPreferences,
    private val installTimes: () -> InstallTimes,
) : StringBackedSettingsStore() {
    init {
        moveDeviceLocalKeys()
        seed((prefs.all + deviceLocalPrefs.all).mapValues { (_, value) -> value.toString() })
    }

    private fun prefsFor(key: String): SharedPreferences =
        if (key in AppSettings.deviceLocalKeys) deviceLocalPrefs else prefs

    override suspend fun persist(key: String, value: String) {
        withContext(Dispatchers.IO) { prefsFor(key).edit().putString(key, value).commit() }
    }

    override suspend fun erase(key: String) {
        withContext(Dispatchers.IO) { prefsFor(key).edit().remove(key).commit() }
    }

    private fun moveDeviceLocalKeys() {
        val held = prefs.all.filterKeys { it in AppSettings.deviceLocalKeys }
        if (held.isEmpty()) return
        val unmoved = held.filterKeys { !deviceLocalPrefs.contains(it) }
        if (unmoved.isNotEmpty() && installTimes().settingsWrittenByEarlierBuild) {
            val moved = deviceLocalPrefs.edit()
            unmoved.forEach { (key, value) -> moved.putString(key, value.toString()) }
            if (!moved.commit()) return
        }
        prefs.edit { for (key in held.keys) remove(key) }
    }

    internal class InstallTimes(val firstInstall: Long, val lastUpdate: Long, val settingsWritten: Long) {
        // Android restores after an install (or an unarchive, an update) and gives each file a pre-install mtime.
        val settingsWrittenByEarlierBuild: Boolean
            get() = lastUpdate > firstInstall && settingsWritten > firstInstall
    }

    companion object {
        private const val PREFS_NAME = "app_settings"

        @Volatile private var instance: PrefsSettingsStore? = null

        /** The process's store: a second one over the same files would hold its own stale snapshot. */
        fun open(context: Context): PrefsSettingsStore = instance ?: synchronized(this) {
            instance ?: context.applicationContext.let { appContext ->
                PrefsSettingsStore(
                    appContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE),
                    // Left out of backups and device transfers by this name: res/xml/backup_rules.xml, data_extraction_rules.xml.
                    appContext.getSharedPreferences("app_settings_device_local", Context.MODE_PRIVATE),
                ) {
                    val packageInfo = appContext.packageManager.getPackageInfo(appContext.packageName, 0)
                    InstallTimes(
                        firstInstall = packageInfo.firstInstallTime,
                        lastUpdate = packageInfo.lastUpdateTime,
                        settingsWritten = File(appContext.dataDir, "shared_prefs/$PREFS_NAME.xml").lastModified(),
                    )
                }
            }.also { instance = it }
        }
    }
}
