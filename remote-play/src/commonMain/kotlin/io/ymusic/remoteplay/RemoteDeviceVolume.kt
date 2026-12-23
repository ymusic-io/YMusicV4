package io.ymusic.remoteplay

import kotlinx.coroutines.flow.StateFlow

/** A host's own system volume, 0..[max]: what its player's volume is a share of. */
data class RemoteDeviceVolume(val value: Int, val max: Int)

/** The system volume of the device a [RemoteHost] runs on. */
interface RemoteDeviceVolumeHost {
    val volume: StateFlow<RemoteDeviceVolume>

    /** Called on the player's thread; [value] is within 0..[RemoteDeviceVolume.max]. */
    fun set(value: Int)
}
