package io.ymusic.ui

import android.view.WindowManager
import androidx.compose.ui.window.PopupProperties

internal actual fun keyboardKeepingMenuProperties(): PopupProperties =
    PopupProperties(flags = WindowManager.LayoutParams.FLAG_WATCH_OUTSIDE_TOUCH or WindowManager.LayoutParams.FLAG_ALT_FOCUSABLE_IM)
