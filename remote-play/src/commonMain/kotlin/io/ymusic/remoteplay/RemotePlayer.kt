package io.ymusic.remoteplay

import io.ymusic.player.AudioTrackState
import io.ymusic.player.CaptionLine
import io.ymusic.player.CaptionState
import io.ymusic.player.LoopMode
import io.ymusic.player.PlayableItem
import io.ymusic.player.PlaybackConfig
import io.ymusic.player.PlaybackState
import io.ymusic.player.PlaybackStatus
import io.ymusic.player.Player
import io.ymusic.player.PlayerError
import io.ymusic.player.Progress
import io.ymusic.player.QueueMore
import io.ymusic.player.QueueOrigin
import io.ymusic.player.QueueSource
import io.ymusic.player.QueueState
import io.ymusic.player.ScaleMode
import io.ymusic.player.SkipSegment
import io.ymusic.player.VideoQualityState
import io.ymusic.player.WatchNextSeen
import io.ymusic.player.isEnded
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import projectcommon.error.CodedError
import kotlin.concurrent.Volatile

/** A command the device did not carry out ([reason] is a [RemoteRefusalReason]), or one that was never sent. */
data class RemoteRefusal(val command: String, val reason: String)

/** A page of the device's queue failed to load there, with the device's own code for it. */
class RemoteQueuePageException(override val code: String) :
    Exception("the remote device's queue page failed: $code"),
    CodedError {
    override val userMessage: String? = null
}

/**
 * A [Player] whose playback is another device's: [status], [progress] and [queue] are that device's state as its
 * [RemoteHost] reports it, and the mutators send it commands. Nothing plays here. Made and connected by
 * [RemoteDevices]; while no device is connected it keeps the last state it was told, the play-head standing still,
 * and every command is refused [RemoteRefusalReason.NOT_CONNECTED].
 *
 * A command's effect shows when the device reports it, not before. Queue positions are translated to the device's
 * entry ids as this player sees the queue when called, so a command made against a view the device has since
 * changed still names the entry meant.
 *
 * [progress] is extrapolated from the device's last play-head facts, about twice a second while something collects
 * it and the device plays; read without a collector it is the last value published.
 *
 * [videoQuality] is the device's, and [selectVideoQuality] asks it for another, where it lists that capability.
 * [live] is the station the device follows; [liveJoin], [liveSync] and [livePick] steer it, where it lists
 * [RemoteCapability.LIVE]. Seeks, skips and jumps are the same commands as ever: the device takes them out of sync.
 *
 * Where the device lists [RemoteCapability.SOUND], [config] carries its pitch, equalizer, bass, virtualizer and
 * preamp, and whether its own audio effects are bypassed for the system's ([PlaybackConfig.inAppAudioFx], its own
 * setting, which [setInAppAudioFx] does not change); [setPitch], [setEqBands], [setEqBand], [setBassBoost],
 * [setVirtualizer] and [setPreamp] set them there. The device runs the sleep timer: [sleepTimerMs] counts down from
 * what it last reported, each second while something collects it, and [setSleepTimer] and [setSleepAfterCurrent]
 * arm and disarm it there.
 *
 * What makes no sense from afar does nothing, and its state reads as the default: captions, audio tracks, stable
 * volume, audio-only, scale mode, ducking, fade gain, rate nudge, the video-hidden hint, skip segments (the device
 * arms its own), the three locks (they are the device's own; [queueLocked], [orderLock] and [rateLocked] mirror
 * them), [preloadNext], [refreshOnNext], [reload], [prepareYoutubeEngine] and [release] (the [RemoteDevices] that
 * made this player owns it).
 */
class RemotePlayer internal constructor(
    scope: CoroutineScope,
    private val clockMs: () -> Long = ::monotonicMs,
) : Player {
    private class View(
        val session: ControllerSession?,
        val entries: RemoteEntries,
        val meta: WireQueueMeta,
        val playback: WirePlayback,
        val clockOffsetMs: Long,
        val tone: WireTone = WireTone(),
        val sleep: WireSleep? = null,
    ) {
        fun copy(
            session: ControllerSession? = this.session,
            entries: RemoteEntries = this.entries,
            meta: WireQueueMeta = this.meta,
            playback: WirePlayback = this.playback,
            clockOffsetMs: Long = this.clockOffsetMs,
            tone: WireTone = this.tone,
            sleep: WireSleep? = this.sleep,
        ) = View(session, entries, meta, playback, clockOffsetMs, tone, sleep)
    }

    /** Written by the one running session, read by the mutators on any thread. */
    @Volatile
    private var view = View(null, RemoteEntries.EMPTY, WireQueueMeta(), WirePlayback(), 0L)
    private val views = MutableStateFlow(view)

    private val mutableDevice = MutableStateFlow<RemoteDeviceIdentity?>(null)

    /** The connected device as it names itself; null before the first connection. */
    val device: StateFlow<RemoteDeviceIdentity?> = mutableDevice.asStateFlow()

    private val mutableCapabilities = MutableStateFlow<Set<String>>(emptySet())

    /** What the connected device said it can do ([RemoteCapability]); what it lacks is not asked of it. */
    val capabilities: StateFlow<Set<String>> = mutableCapabilities.asStateFlow()

    private val mutableRefusals = MutableSharedFlow<RemoteRefusal>(extraBufferCapacity = 16)

    /** Commands that did not happen, for the UI to say why. */
    val refusals: SharedFlow<RemoteRefusal> = mutableRefusals.asSharedFlow()

    private val mutableStatus = MutableStateFlow(PlaybackStatus(state = PlaybackState.Idle))
    override val status: StateFlow<PlaybackStatus> = mutableStatus.asStateFlow()

    private val mutableProgress = MutableStateFlow(Progress(seekable = false))
    override val progress: StateFlow<Progress> = mutableProgress.asStateFlow()

    private val mutableQueue = MutableStateFlow(QueueState())
    override val queue: StateFlow<QueueState> = mutableQueue.asStateFlow()

    private val mutableConfig = MutableStateFlow(PlaybackConfig())
    override val config: StateFlow<PlaybackConfig> = mutableConfig.asStateFlow()

    private val mutableDeviceVolume = MutableStateFlow<RemoteDeviceVolume?>(null)

    /** The device's own system volume, apart from [volume]; null while it lists no [RemoteCapability.DEVICE_VOLUME]. */
    val deviceVolume: StateFlow<RemoteDeviceVolume?> = mutableDeviceVolume.asStateFlow()

    private val mutableRateLocked = MutableStateFlow(false)
    override val rateLocked: StateFlow<Boolean> = mutableRateLocked.asStateFlow()

    private val mutableOrderLock = MutableStateFlow<LoopMode?>(null)
    override val orderLock: StateFlow<LoopMode?> = mutableOrderLock.asStateFlow()

    private val mutableQueueLocked = MutableStateFlow(false)
    override val queueLocked: StateFlow<Boolean> = mutableQueueLocked.asStateFlow()

    private val mutableLive = MutableStateFlow<RemoteLiveState?>(null)

    /** The live station the device follows, as it reports it; null while it follows none or reports none. */
    val live: StateFlow<RemoteLiveState?> = mutableLive.asStateFlow()

    private val mutableVideoQuality = MutableStateFlow(VideoQualityState.DEFAULT)
    override val videoQuality: StateFlow<VideoQualityState> = mutableVideoQuality.asStateFlow()
    override val captions: StateFlow<CaptionState> = MutableStateFlow(CaptionState.DEFAULT)
    override val captionLines: StateFlow<List<CaptionLine>> = MutableStateFlow(emptyList())
    override val audioTracks: StateFlow<AudioTrackState> = MutableStateFlow(AudioTrackState.DEFAULT)
    override val audioSessionId: StateFlow<Int> = MutableStateFlow(0)
    private val mutableSleepTimerMs = MutableStateFlow<Long?>(null)
    override val sleepTimerMs: StateFlow<Long?> = mutableSleepTimerMs.asStateFlow()
    private val mutableSleepAfterCurrent = MutableStateFlow(false)
    override val sleepAfterCurrent: StateFlow<Boolean> = mutableSleepAfterCurrent.asStateFlow()
    override val watchNextSeen: SharedFlow<WatchNextSeen> = MutableSharedFlow<WatchNextSeen>().asSharedFlow()
    override val skipSegments: StateFlow<List<SkipSegment>> = MutableStateFlow(emptyList())

    init {
        scope.launch {
            val watched = mutableProgress.subscriptionCount.map { it > 0 }.distinctUntilChanged()
            combine(views, watched) { view, collected -> view to collected }.collectLatest { (view, collected) ->
                publishProgress(view)
                if (view.session != null && view.playback.advancing && collected) {
                    while (true) {
                        delay(PROGRESS_TICK_MS)
                        publishProgress(view)
                    }
                }
            }
        }
        scope.launch {
            val watched = mutableSleepTimerMs.subscriptionCount.map { it > 0 }.distinctUntilChanged()
            combine(views, watched) { view, collected -> view to collected }.collectLatest { (view, collected) ->
                publishSleep(view)
                if (view.session != null && view.sleep?.remainingMs != null && collected) {
                    while (true) {
                        val left = mutableSleepTimerMs.value ?: break
                        if (left <= 0L) break
                        // To the next whole second left, as the device's own timer ticks.
                        delay((left % SLEEP_TICK_MS).takeIf { it > 0L } ?: SLEEP_TICK_MS)
                        publishSleep(view)
                    }
                }
            }
        }
    }

    internal fun onState(
        session: ControllerSession,
        device: RemoteDeviceIdentity,
        entries: RemoteEntries,
        meta: WireQueueMeta,
        playback: WirePlayback,
        clockOffsetMs: Long,
        capabilities: Set<String>,
        tone: WireTone,
        sleep: WireSleep?,
    ) {
        mutableCapabilities.value = capabilities
        mutableDevice.value = device
        show(View(session, entries, meta, playback, clockOffsetMs, tone, sleep), queueChanged = true, playbackChanged = true)
    }

    internal fun onQueue(entries: RemoteEntries, meta: WireQueueMeta) =
        show(view.copy(entries = entries, meta = meta), queueChanged = true, playbackChanged = false)

    internal fun onPlayback(playback: WirePlayback) =
        show(view.copy(playback = playback), queueChanged = false, playbackChanged = true)

    internal fun onQuality(quality: VideoQualityState) {
        mutableVideoQuality.value = quality
    }

    internal fun onLive(live: RemoteLiveState?) {
        mutableLive.value = live
    }

    internal fun onTone(tone: WireTone) = show(view.copy(tone = tone), queueChanged = false, playbackChanged = true)

    internal fun onSleep(sleep: WireSleep?) = show(view.copy(sleep = sleep), queueChanged = false, playbackChanged = false)

    internal fun onClock(clockOffsetMs: Long) {
        if (clockOffsetMs != view.clockOffsetMs) show(view.copy(clockOffsetMs = clockOffsetMs), queueChanged = false, playbackChanged = false)
    }

    internal fun onRefused(command: String, reason: String) {
        mutableRefusals.tryEmit(RemoteRefusal(command, reason))
    }

    /** [session] ended: the last state stays on show, the play-head stands still. */
    internal fun onDisconnected(session: ControllerSession) {
        val current = view
        if (current.session !== session) return
        val stoodStill = current.playback.copy(
            positionMs = positionNow(current),
            atMs = 0L,
            status = if (current.playback.advancing) PlaybackStatusName.BUFFERING else current.playback.status,
        )
        val sleepStill = current.sleep?.copy(remainingMs = sleepNow(current), atMs = 0L)
        show(current.copy(session = null, playback = stoodStill, clockOffsetMs = 0L, sleep = sleepStill), queueChanged = false, playbackChanged = true)
    }

    /**
     * Tells the device to stop and to empty its queue, and waits up to [timeoutMs] for its answers; nothing when none
     * is connected. A locked queue stays, stopped.
     */
    internal suspend fun stopAndClear(timeoutMs: Long) {
        val session = view.session ?: return
        val answers = listOf(RemoteCommand.STOP, RemoteCommand.CLEAR).map { command ->
            CompletableDeferred<String?>().also { session.command(command, {}, it) }
        }
        withTimeoutOrNull(timeoutMs) { answers.awaitAll() }
    }

    /** Back to nothing known: the mode was left. */
    internal fun clear() {
        mutableCapabilities.value = emptySet()
        mutableDevice.value = null
        mutableVideoQuality.value = VideoQualityState.DEFAULT
        mutableLive.value = null
        show(View(null, RemoteEntries.EMPTY, WireQueueMeta(), WirePlayback(), 0L), queueChanged = true, playbackChanged = true)
    }

    private fun show(next: View, queueChanged: Boolean, playbackChanged: Boolean) {
        view = next
        if (queueChanged) {
            val meta = next.meta
            mutableQueue.value = QueueState(
                items = next.entries.items,
                currentIndex = meta.current?.let(next.entries.ids::indexOf) ?: -1,
                loopMode = meta.loop,
                shuffle = meta.shuffle,
                queueId = meta.queueId,
                more = meta.more?.let { more ->
                    val failure = when {
                        !more.failed -> null
                        more.errorCode != null -> RemoteQueuePageException(more.errorCode)
                        else -> Exception("the remote device's queue page failed")
                    }
                    QueueMore(more.total, more.hasMore, more.loading, failure)
                },
                origin = meta.origin,
                entryIds = next.entries.ids,
            )
            mutableQueueLocked.value = meta.queueLocked
            mutableOrderLock.value = if (meta.orderLocked) LoopMode.None else null
            mutableRateLocked.value = meta.rateLocked
        }
        if (playbackChanged) {
            val playback = next.playback
            mutableDeviceVolume.value = playback.deviceVolume
            val state = when (playback.status) {
                PlaybackStatusName.LOADING -> PlaybackState.Uninitialized(isInitializing = true)
                PlaybackStatusName.BUFFERING -> PlaybackState.Prepared(playback.playing, buffering = true, ended = false)
                PlaybackStatusName.READY -> PlaybackState.Prepared(playback.playing, buffering = false, ended = false)
                PlaybackStatusName.ENDED -> PlaybackState.Prepared(playback.playing, buffering = false, ended = true)
                PlaybackStatusName.ERROR -> PlaybackState.Error(
                    PlayerError(
                        code = playback.error?.code ?: "",
                        message = "the remote device failed to play",
                        userMessage = playback.error?.userMessage,
                        canRetry = playback.error?.canRetry ?: false,
                    ),
                )
                else -> PlaybackState.Idle
            }
            mutableStatus.value = PlaybackStatus(state = state, live = playback.live, playWhenReady = playback.playing)
            val tone = next.tone
            mutableConfig.value = PlaybackConfig(
                volume = playback.volume,
                speed = playback.speed,
                pitchFactor = playback.pitch,
                eqBands = tone.eq,
                bassBoostDb = tone.bassDb,
                virtualizer = tone.virtualizer,
                preampDb = tone.preampDb,
                inAppAudioFx = tone.inApp,
            )
        }
        views.value = next
    }

    private fun positionNow(view: View): Long = view.playback.positionAt(clockMs() + view.clockOffsetMs)

    /** The sleep timer's time left, standing still while no device is connected. */
    private fun sleepNow(view: View): Long? {
        val sleep = view.sleep ?: return null
        return if (view.session == null) sleep.remainingMs else sleep.remainingAt(clockMs() + view.clockOffsetMs)
    }

    private fun publishSleep(view: View) {
        mutableSleepTimerMs.value = sleepNow(view)
        mutableSleepAfterCurrent.value = view.sleep?.afterCurrent == true
    }

    private fun publishProgress(view: View) {
        val position = positionNow(view)
        mutableProgress.value = Progress(
            positionMs = position,
            durationMs = view.playback.durationMs ?: Progress.DURATION_UNKNOWN,
            bufferedPositionMs = position,
            seekable = view.playback.seekable,
            isLive = view.playback.live,
        )
    }

    private fun send(command: String, arguments: JsonObjectBuilder.() -> Unit = {}) {
        val session = view.session ?: return refuse(command, RemoteRefusalReason.NOT_CONNECTED)
        session.command(command, arguments)
    }

    private fun refuse(command: String, reason: String) {
        mutableRefusals.tryEmit(RemoteRefusal(command, reason))
    }

    /** [items] as the device can play them; null, refused, when one exists only on this device. */
    private fun sendable(command: String, items: List<PlayableItem>): JsonArray? {
        val entries = ArrayList<JsonObject>(items.size)
        for (item in items) {
            entries += commandEntryJson(item) ?: run {
                refuse(command, RemoteRefusalReason.LOCAL_ITEM)
                return null
            }
        }
        return JsonArray(entries)
    }

    override fun setQueue(
        items: List<PlayableItem>,
        playIndex: Int,
        startPositionMs: Long,
        playWhenReady: Boolean,
        queueId: String?,
        source: QueueSource?,
        origin: QueueOrigin,
    ) = sendQueue(items, playIndex, startPositionMs, playWhenReady, queueId, source, origin, keep = null)

    /** The device plays on the entry this controller saw playing while it still plays it (`setQueue.keep`). */
    override fun setQueueAround(items: List<PlayableItem>, currentIndex: Int, source: QueueSource?, origin: QueueOrigin) =
        sendQueue(items, currentIndex, 0L, true, null, source, origin, keep = view.meta.current)

    private fun sendQueue(
        items: List<PlayableItem>,
        playIndex: Int,
        startPositionMs: Long,
        playWhenReady: Boolean,
        queueId: String?,
        source: QueueSource?,
        origin: QueueOrigin,
        keep: Long?,
    ) {
        if (items.isEmpty()) return clearQueue()
        val entries = sendable(RemoteCommand.SET_QUEUE, items) ?: return
        val start = playIndex.coerceIn(0, items.lastIndex)
        val from = windowStart(entries.size, start)
        val sent = JsonArray(entries.subList(from, minOf(entries.size, from + RemoteHost.MAX_COMMAND_ENTRIES)))
        val resumeToken = source?.resumeToken
        send(RemoteCommand.SET_QUEUE) {
            put("entries", sent)
            put("start", start - from)
            put("pos", startPositionMs.coerceAtLeast(0L))
            put("play", playWhenReady)
            queueId?.let { put("queueId", it) }
            resumeToken?.let { put("source", it) }
            put("origin", origin.name.lowercase())
            keep?.let { put("keep", it) }
        }
    }

    /**
     * Offers [queue], at [positionMs] into its current item, to the device: it takes and plays the queue only while it
     * plays nothing of its own, and answers [RemoteRefusalReason.BUSY] otherwise. Entries that exist only on this device
     * are left out, and nothing is offered when the current one is among them.
     */
    fun offer(queue: QueueState, positionMs: Long) {
        if (RemoteCapability.OFFER !in mutableCapabilities.value) return
        val current = commandEntryJson(queue.currentItem ?: return) ?: return
        val entries = ArrayList<JsonObject>(queue.items.size)
        var start = 0
        queue.items.forEachIndexed { index, item ->
            if (index == queue.currentIndex) {
                start = entries.size
                entries += current
            } else {
                commandEntryJson(item)?.let(entries::add)
            }
        }
        val from = windowStart(entries.size, start)
        val sent = JsonArray(entries.subList(from, minOf(entries.size, from + RemoteHost.MAX_COMMAND_ENTRIES)))
        val resumeToken = queue.more?.resumeToken
        send(RemoteCommand.OFFER) {
            put("entries", sent)
            put("start", start - from)
            put("pos", positionMs.coerceAtLeast(0L))
            put("play", true)
            resumeToken?.let { put("source", it) }
            put("origin", queue.origin.name.lowercase())
        }
    }

    /**
     * The device follows station [room] from its live position. With [ifIdle] only while it plays nothing of its own
     * ([RemoteRefusalReason.BUSY] otherwise), as [offer].
     */
    fun liveJoin(room: String, ifIdle: Boolean = false) {
        if (RemoteCapability.LIVE !in mutableCapabilities.value) return
        send(RemoteCommand.LIVE_JOIN) {
            put("room", room)
            if (ifIdle) put("ifIdle", true)
        }
    }

    /** The device goes back to the live song of the station it follows. */
    fun liveSync() {
        if (RemoteCapability.LIVE in mutableCapabilities.value) send(RemoteCommand.LIVE_SYNC)
    }

    /** [track] of station [room] plays on the device from its start, out of sync. */
    fun livePick(room: String, track: RemoteLiveTrack) {
        if (RemoteCapability.LIVE !in mutableCapabilities.value) return
        send(RemoteCommand.LIVE_PICK) {
            put("room", room)
            put(
                "video",
                buildJsonObject {
                    put("videoId", track.videoId)
                    put("title", track.title)
                    put("channel", track.channel)
                    put("durationMs", track.durationMs)
                },
            )
        }
    }

    override fun loadMore() = send(RemoteCommand.LOAD_MORE)

    /** [owner] means nothing here: the lock's owner is on the device. */
    override fun add(items: List<PlayableItem>, at: Int?, owner: Boolean) {
        if (items.isEmpty()) return
        val entries = sendable(RemoteCommand.ADD, items) ?: return
        val ids = view.entries.ids
        when {
            at == null || at >= ids.size -> sendAdd(entries, toEnd = true) { put("place", AddPlace.END) }
            at <= 0 -> sendAdd(entries, toEnd = false) { put("place", AddPlace.HEAD) }
            else -> {
                val after = ids[at - 1]
                sendAdd(entries, toEnd = false) {
                    put("place", AddPlace.AFTER)
                    put("entry", after)
                }
            }
        }
    }

    override fun preloadNext() = Unit

    override fun addToPlayNext(items: List<PlayableItem>) {
        if (items.isEmpty()) return
        val entries = sendable(RemoteCommand.ADD, items) ?: return
        sendAdd(entries, toEnd = false) { put("place", AddPlace.NEXT) }
    }

    /**
     * [entries] as `add` commands of at most [RemoteHost.MAX_COMMAND_ENTRIES] each, landing in their order: to the end
     * in order, to one place ([toEnd] false) the last command first, as each lands in front of the one before.
     */
    private fun sendAdd(entries: JsonArray, toEnd: Boolean, place: JsonObjectBuilder.() -> Unit) {
        val chunks = entries.chunked(RemoteHost.MAX_COMMAND_ENTRIES)
        for (chunk in if (toEnd) chunks else chunks.asReversed()) {
            send(RemoteCommand.ADD) {
                put("entries", JsonArray(chunk))
                place()
            }
        }
    }

    override fun moveToPlayNext(index: Int) {
        val id = view.entries.ids.getOrNull(index) ?: return
        send(RemoteCommand.MOVE) {
            put("entry", id)
            put("place", AddPlace.NEXT)
        }
    }

    override fun move(from: Int, to: Int) {
        val ids = view.entries.ids
        if (from !in ids.indices || to !in ids.indices || from == to) return
        moveAfter(ids[from], (ids - ids[from]).getOrNull(to - 1))
    }

    override fun move(fromIndex: Int, toIndex: Int, newIndex: Int) {
        val ids = view.entries.ids
        require(fromIndex in 0..toIndex && toIndex <= ids.size) { "move($fromIndex, $toIndex, $newIndex) on ${ids.size} items" }
        val block = ids.subList(fromIndex, toIndex)
        val rest = ids.subList(0, fromIndex) + ids.subList(toIndex, ids.size)
        require(newIndex in 0..rest.size) { "move($fromIndex, $toIndex, $newIndex) on ${ids.size} items" }
        if (block.isEmpty() || newIndex == fromIndex) return
        val after = rest.getOrNull(newIndex - 1)
        if (RemoteCapability.MOVE_BLOCK !in mutableCapabilities.value) {
            var anchor = after
            for (id in block.toList()) {
                moveAfter(id, anchor)
                anchor = id
            }
            return
        }
        val moving = block.toJsonArray()
        send(RemoteCommand.MOVE) {
            put("entries", moving)
            put("after", after)
        }
    }

    private fun moveAfter(id: Long, after: Long?) = send(RemoteCommand.MOVE) {
        put("entry", id)
        put("after", after)
    }

    override fun removeAt(index: Int) {
        val id = view.entries.ids.getOrNull(index) ?: return
        send(RemoteCommand.REMOVE) { put("entries", listOf(id).toJsonArray()) }
    }

    override fun remove(fromIndex: Int, toIndex: Int) {
        val ids = view.entries.ids
        require(fromIndex in 0..toIndex && toIndex <= ids.size) { "remove($fromIndex, $toIndex) on ${ids.size} items" }
        if (fromIndex == toIndex) return
        val gone = ids.subList(fromIndex, toIndex).toJsonArray()
        send(RemoteCommand.REMOVE) { put("entries", gone) }
    }

    override fun clearQueue() = send(RemoteCommand.CLEAR)

    override fun playAt(index: Int) {
        val id = view.entries.ids.getOrNull(index) ?: return
        send(RemoteCommand.JUMP) { put("entry", id) }
    }

    override fun play() = send(RemoteCommand.PLAY)

    override fun pause() = send(RemoteCommand.PAUSE)

    override fun togglePlay() {
        val status = status.value
        when {
            status.state.isEnded() -> {
                seekTo(0L)
                play()
            }
            status.playWhenReady -> pause()
            else -> play()
        }
    }

    override fun stop() = send(RemoteCommand.STOP)

    override fun seekTo(positionMs: Long) = send(RemoteCommand.SEEK) { put("pos", positionMs.coerceAtLeast(0L)) }

    override fun setSkipSegments(item: PlayableItem, segments: List<SkipSegment>) = Unit

    override fun clearSkipSegments() = Unit

    override fun skipNext() = send(RemoteCommand.NEXT)

    override fun skipPrev() = send(RemoteCommand.PREVIOUS)

    override fun fastForward(ms: Long) = seekTo(positionNow(view) + ms)

    override fun rewind(ms: Long) = seekTo(positionNow(view) - ms)

    override fun setLoopMode(mode: LoopMode) = send(RemoteCommand.LOOP) { put("mode", mode.wire) }

    override fun setShuffle(enabled: Boolean) = send(RemoteCommand.SHUFFLE) { put("on", enabled) }

    override fun setOrderLock(loopMode: LoopMode?) = Unit

    override fun replaceAround(items: List<PlayableItem>, currentIndex: Int) = Unit

    override fun setQueueLocked(locked: Boolean) = Unit

    /** The device's volume. */
    override var volume: Float
        get() = view.playback.volume
        set(value) {
            if (RemoteCapability.VOLUME in mutableCapabilities.value) send(RemoteCommand.VOLUME) { put("value", value.coerceIn(0f, 1f)) }
        }

    /** Sets [deviceVolume], where the device lists [RemoteCapability.DEVICE_VOLUME]. */
    fun setDeviceVolume(value: Int) {
        if (RemoteCapability.DEVICE_VOLUME in mutableCapabilities.value) send(RemoteCommand.DEVICE_VOLUME) { put("value", value) }
    }

    override fun setDucked(ducked: Boolean) = Unit

    override fun setVoiceDucked(ducked: Boolean) = Unit

    override fun setVideoHidden(hidden: Boolean) = Unit

    /** The device's speed; refused while its speed is locked. */
    override var speed: Float
        get() = view.playback.speed
        set(value) = send(RemoteCommand.SPEED) { put("value", value.coerceIn(0.25f, 4f)) }

    override fun setRateLocked(locked: Boolean) = Unit

    override fun setFadeGain(gain: Float) = Unit

    override fun setRateNudge(rate: Float) = Unit

    /** The device's pitch; refused while its speed is locked. */
    override fun setPitch(pitch: Float) {
        if (RemoteCapability.SOUND in mutableCapabilities.value) send(RemoteCommand.PITCH) { put("value", pitch.coerceIn(0.5f, 2f)) }
    }

    override fun setEqBands(bands: List<Float>) = sendTone {
        put("eq", JsonArray(List(WireTone.EQ_BANDS) { JsonPrimitive(bands.getOrElse(it) { 0f }.gain()) }))
    }

    /** Only [index]'s band crosses: a band set before it that the device has not reported yet is kept. */
    override fun setEqBand(index: Int, db: Float) {
        if (index !in 0 until WireTone.EQ_BANDS) return
        sendTone { put("eq", JsonArray(List(WireTone.EQ_BANDS) { if (it == index) JsonPrimitive(db.gain()) else JsonNull })) }
    }

    override fun setBassBoost(db: Float) = sendTone { put("bass", db.gain()) }

    override fun setVirtualizer(width: Float) = sendTone { put("virtualizer", width.coerceIn(0f, 2f)) }

    override fun setPreamp(db: Float) = sendTone { put("preamp", db.gain()) }

    private fun sendTone(fields: JsonObjectBuilder.() -> Unit) {
        if (RemoteCapability.SOUND in mutableCapabilities.value) send(RemoteCommand.TONE, fields)
    }

    private fun Float.gain() = coerceIn(-12f, 12f)

    override fun setInAppAudioFx(enabled: Boolean) = Unit

    override fun setStableVolume(enabled: Boolean) = Unit

    override fun setAudioOnly(audioOnly: Boolean) = Unit

    override fun selectVideoQuality(quality: String) {
        if (RemoteCapability.QUALITY in mutableCapabilities.value) send(RemoteCommand.QUALITY) { put("value", quality) }
    }

    override fun selectCaption(languageCode: String?) = Unit

    override fun setCaptionVisible(visible: Boolean) = Unit

    override fun setScaleMode(mode: ScaleMode) = Unit

    override fun selectAudioTrack(id: String) = Unit

    /** Arms the device's timer for [durationMs], or disarms both of its sleeps. */
    override fun setSleepTimer(durationMs: Long?) {
        if (RemoteCapability.SOUND !in mutableCapabilities.value) return
        send(RemoteCommand.SLEEP) { put("ms", durationMs?.coerceIn(1L, WireSleep.MAX_MS)) }
    }

    override fun setSleepAfterCurrent(enabled: Boolean) {
        if (RemoteCapability.SOUND in mutableCapabilities.value) send(RemoteCommand.SLEEP_AFTER_CURRENT) { put("on", enabled) }
    }

    override fun refreshOnNext() = Unit

    override fun reload() = Unit

    override fun prepareYoutubeEngine() = Unit

    override fun release() = Unit

    private companion object {
        const val PROGRESS_TICK_MS = 500L
        const val SLEEP_TICK_MS = 1_000L

        /** Where the [RemoteHost.MAX_COMMAND_ENTRIES] of [size] entries a command carries begin, [start] in the middle. */
        fun windowStart(size: Int, start: Int): Int =
            (start - RemoteHost.MAX_COMMAND_ENTRIES / 2).coerceIn(0, (size - RemoteHost.MAX_COMMAND_ENTRIES).coerceAtLeast(0))
    }
}
