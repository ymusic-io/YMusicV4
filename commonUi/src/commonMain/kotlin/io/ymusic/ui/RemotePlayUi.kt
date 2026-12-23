package io.ymusic.ui

import androidx.compose.runtime.compositionLocalOf
import io.ymusic.remoteplay.RemoteController
import io.ymusic.settings.SettingsStore
import kotlinx.coroutines.flow.StateFlow

/** What the account page of a device that lets itself be controlled shows: its switch, and who controls it now. */
internal class RemoteControlPanel(val settings: SettingsStore, val controllers: StateFlow<List<RemoteController>>)

/** Null on a device that only controls others. */
internal val LocalRemoteControl = compositionLocalOf<RemoteControlPanel?> { null }
