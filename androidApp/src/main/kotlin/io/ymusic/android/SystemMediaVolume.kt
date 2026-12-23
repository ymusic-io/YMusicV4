package io.ymusic.android

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioManager
import androidx.core.content.ContextCompat
import io.ymusic.remoteplay.RemoteDeviceVolume
import io.ymusic.remoteplay.RemoteDeviceVolumeHost
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** The system's media volume, for the device that controls this one. One per process: it listens for good. */
class SystemMediaVolume private constructor(context: Context, private val audio: AudioManager) : RemoteDeviceVolumeHost {
    private val mutableVolume = MutableStateFlow(read())
    override val volume: StateFlow<RemoteDeviceVolume> = mutableVolume.asStateFlow()

    init {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                mutableVolume.value = read()
            }
        }
        ContextCompat.registerReceiver(context, receiver, IntentFilter(VOLUME_CHANGED), ContextCompat.RECEIVER_NOT_EXPORTED)
    }

    override fun set(value: Int) {
        audio.setStreamVolume(AudioManager.STREAM_MUSIC, value, AudioManager.FLAG_SHOW_UI)
        mutableVolume.value = read()
    }

    private fun read() =
        RemoteDeviceVolume(audio.getStreamVolume(AudioManager.STREAM_MUSIC), audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC))

    companion object {
        /** AudioManager.VOLUME_CHANGED_ACTION, which the SDK hides. */
        private const val VOLUME_CHANGED = "android.media.VOLUME_CHANGED_ACTION"

        /** Null where the volume is fixed: only the screen or the receiver behind this device sets it. */
        fun of(context: Context): SystemMediaVolume? {
            val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
            return if (audio.isVolumeFixed) null else SystemMediaVolume(context.applicationContext, audio)
        }
    }
}
