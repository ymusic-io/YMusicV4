package io.ymusic.android

import android.content.Context
import android.content.pm.PackageManager

/**
 * The "Support Development" app, sold on Google Play: having it installed is YMusic's legacy premium. Nothing is
 * verified — installed is enough.
 */
internal object SupportApp {
    const val PACKAGE = "com.kdev.ymusic.support"

    fun installed(context: Context): Boolean = try {
        context.packageManager.getPackageInfo(PACKAGE, 0)
        true
    } catch (_: PackageManager.NameNotFoundException) {
        false
    }
}
