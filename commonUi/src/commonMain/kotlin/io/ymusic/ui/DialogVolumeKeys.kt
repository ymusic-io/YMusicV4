package io.ymusic.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf

/** [RemotePlayMode.stepVolume]; null outside the app's tree. */
internal val LocalVolumeKeys = staticCompositionLocalOf<RemotePlayMode?> { null }

/**
 * Inside a dialog's or a sheet's content: the hardware volume keys its window gets are the played-on device's volume,
 * as they are in the app's own window. Only Android has a window per dialog and lets an app take those keys.
 */
@Composable
internal expect fun DialogVolumeKeys()
