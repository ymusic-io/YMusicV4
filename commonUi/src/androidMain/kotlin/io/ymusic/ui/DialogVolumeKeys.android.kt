package io.ymusic.ui

import android.view.KeyEvent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalView
import androidx.core.view.ViewCompat

@Composable
internal actual fun DialogVolumeKeys() {
    val mode = LocalVolumeKeys.current ?: return
    val view = LocalView.current
    DisposableEffect(view, mode) {
        val listener = ViewCompat.OnUnhandledKeyEventListenerCompat { _, event ->
            when (event.keyCode) {
                KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_VOLUME_DOWN ->
                    if (event.action == KeyEvent.ACTION_DOWN) {
                        mode.stepVolume(up = event.keyCode == KeyEvent.KEYCODE_VOLUME_UP)
                    } else {
                        mode.takesVolumeKeys
                    }
                else -> false
            }
        }
        ViewCompat.addOnUnhandledKeyEventListener(view, listener)
        onDispose { ViewCompat.removeOnUnhandledKeyEventListener(view, listener) }
    }
}
