package io.ymusic.ui

import io.ymusic.player.PlayableItem
import io.ymusic.player.PlaybackState
import io.ymusic.player.Player
import io.ymusic.player.PlayerError
import io.ymusic.player.QueueOrigin
import io.ymusic.player.SkipSegment
import io.ymusic.ymix.YmixPlay
import io.ymusic.ymix.YmixRoom
import io.ymusic.ymix.YmixRoomState
import io.ymusic.ymix.YmixStation
import io.ymusic.ymix.YmixTrack
import kmpcommon.log.Logger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.transformLatest
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.time.TimeSource

/** Every queue live mode makes is `ymix:<roomId>`; any other queue means the user left live. */
internal const val YMIX_QUEUE_PREFIX = "ymix:"

/**
 * The player's live mode for the watched [room]: while [following], the player is on the room's track at the live
 * position (`serverNow - startsAt`). A station's queue is its whole playlist in its own order, wherever the live track
 * is in it ([arrange]); a voting room's is the track, then its prefetched next.
 *
 * [YmixLiveSync] reads how far off live the player is and decides what that is worth; a steady song a little off
 * beats one that keeps cutting out. Every jump is aimed ahead of live by how long such jumps take this device.
 *  - While the player is silent anyway (a load, the start of a track, back from a pause) a seek costs little: the
 *    track is seeked to live ([align], at most [MAX_ALIGN_SEEKS] times), then the volume fades in.
 *  - While it plays ([correctDrift]), a small drift is played out at a slightly different speed. A larger one is
 *    seeked, once live is buffered, or past [YmixLiveSync.FAR_MS] even when it is not, muted until it plays again.
 *    Each such seek makes the next one wait longer, so a device that cannot keep up settles for being a bit off.
 *  - Close to its end a track is left alone: the next one starts at live. When the room moves on while the player
 *    plays its own last [YmixLiveSync.FAR_MS], it plays them out.
 *
 * A play's skipped intro and outro ([YmixPlay.skipStartMs], [YmixPlay.skipEndMs], decided by the server) are the
 * player's skip segments for everybody, whatever their own SponsorBlock setting; the live position starts past the
 * intro, and [livePlay] lets the UI show the trimmed length. The volume fades out [FADE_OUT_LEAD_MS] before the
 * player's own copy of a play ends, wherever the room is, and stays down through the switch, the intro skip and the
 * alignment of the next, which fades it back in: the one its `now` starts, or, when that comes [NOW_GRACE_MS] late,
 * the one the player's own switch to it starts.
 * A live track the player fails on is reported once, and is [failed] until the room plays a later one.
 *
 * A voting room is [locked]: no seek or skip, and pausing leaves live ([behind], "Back to live"). A station plays in
 * sync until the listener goes their own way: a pause, or a seek, skip or pick through [seekTo], [skipNext], [skipPrev],
 * [playAt] or [playOwn], leaves sync ([outOfSync]) until [syncWithEveryone]. Out of sync the room's plays are not
 * followed and nothing is corrected: the playlist plays on from the listener's song and loops. A song that is not the
 * live one plays as it would outside ymix, the listener's SponsorBlock included; picking the live track goes back in
 * sync. Playing anything else ends live mode. In sync or
 * not, a station's queue is its playlist from the live song on ([liveFirst]), turning over as that song changes.
 *
 * Following ends, the player keeping what it plays as a queue of its own, when the player's queue becomes another one,
 * when the room is gone (`unknown_room`: a deleted station), when a station is off air and its last play has ended
 * ([YmixRoomState.playingAt]), and [START_TIMEOUT_MS] after [start] when no play of the room has loaded.
 *
 * The room is held while a ymix screen is on screen ([holdOnScreen]) or live mode follows it, and left
 * [LEAVE_AFTER_MS] after neither does. It counts this listener ([YmixRoom.listen]) exactly while [following], in sync
 * or not.
 *
 * Player calls are main-thread only: [scope] must be a main one.
 */
class YmixLive(
    private val player: Player,
    private val room: YmixRoom,
    private val scope: CoroutineScope,
    logger: Logger?,
) {
    private val log = logger?.fork("ymix-live")
    private val mutableFollowing = MutableStateFlow(false)
    private val mutableBehind = MutableStateFlow(false)
    private val mutableOutOfSync = MutableStateFlow(false)

    /** The player plays the room: its rules (speed, order, queue) hold, in sync or not. */
    val following: StateFlow<Boolean> = mutableFollowing.asStateFlow()

    /** Following a voting room: seeking and skipping are off. */
    val locked: StateFlow<Boolean> = combine(mutableFollowing, room.state.map { it.roomId }.distinctUntilChanged()) { following, roomId ->
        following && roomId != null && !YmixStation.isStationId(roomId)
    }.stateIn(scope, SharingStarted.Eagerly, false)

    private val screensShown = MutableStateFlow(0)

    /** Following a voting room, but paused off the live position. */
    val behind: StateFlow<Boolean> = mutableBehind.asStateFlow()

    /** Following a station on the listener's own way through its playlist, off everyone's. */
    val outOfSync: StateFlow<Boolean> = mutableOutOfSync.asStateFlow()

    /** The play the player was on when it left sync: its trim is known. */
    private var ownPlay: YmixPlay? = null

    private val mutableLivePlay = MutableStateFlow<YmixPlay?>(null)

    /**
     * The room's play the player is on while following: its trim is the track's skip segments and what the UI's
     * progress leaves out. Null on a song that is not the room's play.
     */
    val livePlay: StateFlow<YmixPlay?> = mutableLivePlay.asStateFlow()

    private val mutableFailed = MutableStateFlow<LiveFailure?>(null)

    /** The room's play the player failed on while following, until the room plays a later one. */
    val failed: StateFlow<LiveFailure?> = mutableFailed.asStateFlow()
    private var fadeOutJob: Job? = null

    private val startedAt = TimeSource.Monotonic.markNow()
    private val sync = YmixLiveSync()
    private var loadedSeq: Long? = null
    private var loadedAtMs = 0L
    private var reportedSeq: Long? = null
    private var alignJob: Job? = null
    private var startTimeout: Job? = null

    /** The volume is faded out for an alignment; whichever alignment runs next fades it back in. */
    private var silenced = false

    /** The last reason a drift was left as it is, logged once. */
    private var waiting: Wait? = null

    init {
        room.listen(false)
        scope.launch {
            combine(screensShown, mutableFollowing) { screens, following -> screens > 0 || following }.distinctUntilChanged().collectLatest { held ->
                if (!held) {
                    delay(LEAVE_AFTER_MS)
                    room.leave()
                }
            }
        }
        scope.launch {
            room.state.map { it.roomId to it.now }.distinctUntilChanged().collect { (roomId, now) ->
                mutableFailed.update { failed -> failed?.takeIf { it.roomId == roomId && now != null && now.seq <= it.seq } }
                if (mutableFollowing.value && !mutableBehind.value && !mutableOutOfSync.value) now?.let { load(it, force = false) }
                if (mutableFollowing.value) arrange()
            }
        }
        scope.launch {
            room.state.map { it.next }.distinctUntilChanged().collect { next ->
                if (mutableFollowing.value) arrange()
                if (mutableFollowing.value && !mutableOutOfSync.value && next != null) queueNext(next)
            }
        }
        scope.launch {
            // The prefetched next becomes current before its `now` comes: its trim applies from its first moment.
            player.queue.map { (it.currentItem as? PlayableItem.YtMedia)?.videoId }.distinctUntilChanged().collect { videoId ->
                if (!mutableFollowing.value || !currentIsLive() || videoId == null) return@collect
                arrange()
                if (mutableOutOfSync.value) return@collect armOwn(videoId)
                val state = room.state.value
                val play = listOfNotNull(state.now, state.next).firstOrNull { it.videoId == videoId }
                if (play == null) {
                    // The creator changed the order after the next play was picked. A next already over is left
                    // alone: its `now` was missed, and a load there lands on its end.
                    state.next?.takeIf { room.serverNow() < it.endsAt }?.let { return@collect load(it, force = true) }
                    armOwn(videoId)
                    if (silenced) {
                        alignJob?.cancel()
                        alignJob = scope.launch { fadeIn() }
                    }
                    return@collect
                }
                track(videoId)
                armTrim(play)
                if (play.seq == state.now?.seq) loadedSeq = play.seq
                // Down from the outro's fade: its `now` aligns it, else this, once `now` is late.
                if (silenced && alignJob?.isActive != true) {
                    align(play, notBefore = if (play.seq == state.now?.seq) null else play.startsAt + NOW_GRACE_MS)
                }
            }
        }
        scope.launch {
            player.queue.map { it.queueId }.distinctUntilChanged().drop(1).collect { queueId ->
                if (mutableFollowing.value && queueId?.startsWith(YMIX_QUEUE_PREFIX) != true) stopFollowing()
            }
        }
        scope.launch {
            combine(mutableFollowing, room.state.map { it.error }.distinctUntilChanged()) { following, error -> following && error == UNKNOWN_ROOM }
                .collect { gone ->
                    if (!gone) return@collect
                    log?.log(Logger.Level.INFO, "ymix: ${room.state.value.roomId} is gone, not following")
                    stopFollowing()
                }
        }
        scope.launch {
            combine(mutableFollowing, room.state.map { it.station?.onAir == false }.distinctUntilChanged()) { following, offAir -> following && offAir }
                .distinctUntilChanged()
                .collectLatest { offAir ->
                    if (!offAir) return@collectLatest
                    // No frame says the last play ended.
                    while (true) {
                        val play = room.state.value.playingAt(room.serverNow()) ?: break
                        delay((play.endsAt - room.serverNow()).coerceAtLeast(POLL_MS))
                    }
                    log?.log(Logger.Level.INFO, "ymix: ${room.state.value.roomId} is off air and its last play is over, not following")
                    stopFollowing()
                }
        }
        scope.launch {
            room.state.map { it.playlist }.distinctUntilChanged().collect { if (mutableFollowing.value) arrange() }
        }
        scope.launch {
            player.status.collect { status ->
                if (!mutableFollowing.value || mutableOutOfSync.value) return@collect
                val prepared = status.state as? PlaybackState.Prepared
                if (prepared == null || prepared.buffering || prepared.ended || !prepared.playWhenReady) sync.interrupted()
                if (isStation()) {
                    // The user's intent, not the engine's state: a load reports the last track's pause until it plays.
                    if (!status.playWhenReady && currentIsLive() && player.queue.value.currentItem != null) return@collect leaveSync()
                } else if (prepared != null && !prepared.ended && !prepared.buffering) {
                    val resumed = mutableBehind.value && prepared.playWhenReady
                    mutableBehind.value = !prepared.playWhenReady
                    if (resumed) resumeLive()
                }
                val error = status.error ?: return@collect
                if (!currentIsLive()) return@collect
                // The prefetched next can fail before its `now` comes: the seq is the failing item's own.
                val failed = (player.queue.value.currentItem as? PlayableItem.YtMedia)?.videoId ?: return@collect
                val state = room.state.value
                val seq = (state.now?.takeIf { it.videoId == failed } ?: state.next?.takeIf { it.videoId == failed })?.seq
                if (seq != null) state.roomId?.let { mutableFailed.value = LiveFailure(it, seq, error) }
                if (seq != null && seq != reportedSeq) {
                    reportedSeq = seq
                    log?.log(Logger.Level.WARN, "ymix: live track seq=$seq failed to play: ${error.code}")
                    scope.launch { room.reportUnplayable(seq) }
                }
            }
        }
        scope.launch {
            player.progress.map { it.positionMs }.distinctUntilChanged().collect(::reported)
        }
        scope.launch {
            mutableFollowing.collectLatest { following ->
                while (following) delay(correctDrift())
            }
        }
    }

    /** Holds the room for a ymix screen on screen (the app started) until cancelled. */
    suspend fun holdOnScreen(): Nothing {
        screensShown.update { it + 1 }
        try {
            awaitCancellation()
        } finally {
            screensShown.update { it - 1 }
        }
    }

    /**
     * Plays the room from its live position: now, or once its `state` brings a play. Following ends again when none has
     * loaded [START_TIMEOUT_MS] later.
     */
    fun start() {
        mutableOutOfSync.value = false
        ownPlay = null
        follow(true)
        mutableBehind.value = false
        room.state.value.playingAt(room.serverNow())?.let { load(it, force = true) }
        startTimeout?.cancel()
        startTimeout = scope.launch {
            delay(START_TIMEOUT_MS)
            if (!mutableFollowing.value || onRoomQueue()) return@launch
            log?.log(Logger.Level.INFO, "ymix: no play of ${room.state.value.roomId} loaded in ${START_TIMEOUT_MS / 1000} s, not following")
            stopFollowing()
        }
    }

    /** Out of sync: back to the station's live play at its live position, in sync again. */
    fun syncWithEveryone() = start()

    /** A seek from any control; false when it isn't live mode's (the player takes it). */
    fun seekTo(positionMs: Long): Boolean = onOwnWay { player.seekTo(positionMs) }

    /** The next song from any control; false when it isn't live mode's. */
    fun skipNext(): Boolean = onOwnWay { player.skipNext() }

    /** The previous song from any control, or the start of this one; false when it isn't live mode's. */
    fun skipPrev(): Boolean = onOwnWay { player.skipPrev() }

    /**
     * A jump to the player's queue item [index], in sync when it is the live track, which does nothing while that is
     * [failed]; false when it isn't live mode's.
     */
    fun playAt(index: Int): Boolean {
        val picked = (player.queue.value.items.getOrNull(index) as? PlayableItem.YtMedia)?.videoId
        val state = room.state.value
        val live = state.playingAt(room.serverNow())
        if (mutableFollowing.value && isStation() && picked != null && picked == live?.videoId) {
            val failed = mutableFailed.value?.let { it.roomId == state.roomId && it.seq == live?.seq } == true
            if (mutableOutOfSync.value && !failed) start()
            return true
        }
        return onOwnWay { player.playAt(index) }
    }

    /** [control] takes a followed station out of sync; a voting room ignores it. False when nothing is followed. */
    private fun onOwnWay(control: () -> Unit): Boolean {
        if (!mutableFollowing.value) return false
        if (isStation()) {
            leaveSync()
            control()
        }
        return true
    }

    /**
     * [track] of the joined station plays for this listener alone, from its start and out of sync, the playlist going on
     * from it. Follows the station when the player doesn't.
     */
    fun playOwn(track: YmixTrack) {
        val roomId = room.state.value.roomId?.takeIf(YmixStation::isStationId) ?: return
        follow(true)
        mutableBehind.value = false
        leaveSync()
        val queue = player.queue.value
        val held = if (queue.queueId == queueIdOf(roomId)) queue.items.indexOfFirst { it.videoId() == track.videoId } else -1
        if (held >= 0) return player.playAt(held)
        val (items, index) = playlistAround(track.toItem(), at = 0)
        player.setQueue(items, index, queueId = queueIdOf(roomId), origin = QueueOrigin.Single)
        armOwn(track.videoId)
    }

    /** Back to the live position after a pause. */
    fun backToLive() {
        if (!mutableFollowing.value) return start()
        mutableBehind.value = false
        if (currentIsLive() && loadedSeq == room.state.value.now?.seq) player.play()
        resumeLive()
    }

    /** From a paused position, which is known exactly: a seek need not wait for the track to play. */
    private fun resumeLive() {
        val now = room.state.value.now ?: return
        if (!currentIsLive() || loadedSeq != now.seq) return load(now, force = true)
        if (alignJob?.isActive == true) return
        silence()
        sync.silentSeek(player.progress.value.positionMs, livePoint(now))?.let { seek(now, it, player.progress.value.positionMs) }
        align(now)
    }

    /** Ends live mode, the player keeping its track: the room is going away. */
    fun stop() {
        if (mutableFollowing.value) stopFollowing()
    }

    private fun follow(on: Boolean) {
        mutableFollowing.value = on
        room.listen(on)
    }

    private fun stopFollowing() {
        follow(false)
        mutableOutOfSync.value = false
        ownPlay = null
        mutableBehind.value = false
        loadedSeq = null
        startTimeout?.cancel()
        startTimeout = null
        alignJob?.cancel()
        alignJob = null
        fadeOutJob?.cancel()
        fadeOutJob = null
        // Skips armed off a play are this class's to clear; a song's own belong to SponsorBlockCoordinator.
        if (mutableLivePlay.value != null) player.clearSkipSegments()
        mutableLivePlay.value = null
        mutableFailed.value = null
        silenced = false
        track(null)
        player.setFadeGain(1f)
    }

    private fun load(play: YmixPlay, force: Boolean) {
        if (!force && onRoomQueue()) {
            // The prefetched next became current on its own: aligned while it is still silent, else by [correctDrift].
            if (currentVideoId() == play.videoId) {
                loadedSeq = play.seq
                loadedAtMs = nowMs()
                armTrim(play)
                if (silenced) align(play)
                return
            }
            if (playingOut(play)) return
        }
        val roomId = room.state.value.roomId ?: return
        loadedSeq = play.seq
        loadedAtMs = nowMs()
        val (items, index) = playlistAround(play.toItem(), at = 0)
        silence()
        val live = livePositionMs(play)
        val target = (live + sync.loadLatency.ms).coerceAtMost(play.mediaEndMs).coerceAtLeast(play.skipStartMs)
        log?.log(Logger.Level.INFO, "ymix sync: seq=${play.seq} load at ${target}ms, live $live + ${target - live}")
        // A load with no YouTube media ready also starts the engine's session, seconds that no later load takes.
        val warm = player.queue.value.currentItem is PlayableItem.YtMedia && (player.status.value.state as? PlaybackState.Prepared)?.buffering == false
        track(play.videoId)
        player.setQueue(
            items,
            playIndex = index,
            startPositionMs = target,
            queueId = queueIdOf(roomId),
            origin = QueueOrigin.Single,
        )
        sync.jumped(nowMs(), fromMs = null, toMs = target, leadMs = target - live, latency = sync.loadLatency, learns = warm)
        if (room.state.value.next != null) player.preloadNext()
        armTrim(play)
        align(play)
    }

    /**
     * The room is on [play] and the player, a little late, on the last seconds before it, with [play] queued next. Not
     * when [play] started before those seconds were due: the room cut the song short.
     */
    private fun playingOut(play: YmixPlay): Boolean {
        val queue = player.queue.value
        val next = queue.items.getOrNull(queue.currentIndex + 1) ?: queue.items.firstOrNull()
        val ending = mutableLivePlay.value?.takeIf { it.videoId == currentVideoId() } ?: return false
        if (play.startsAt < ending.endsAt) return false
        val leftMs = ending.mediaEndMs - (sync.positionMs(nowMs()) ?: return false)
        return next?.videoId() == play.videoId && leftMs <= YmixLiveSync.FAR_MS && room.serverNow() - play.startsAt <= 2 * YmixLiveSync.FAR_MS
    }

    /**
     * [play] is the player's current track: its skipped intro and outro become the player's skip segments, [livePlay]
     * shows its trim, and the volume is set to fade out [FADE_OUT_LEAD_MS] before the player's own copy of it ends.
     */
    private fun armTrim(play: YmixPlay) {
        if (!armSegments(play)) return
        fadeOutJob?.cancel()
        fadeOutJob = scope.launch {
            awaitOutro(play)
            val playing = (player.queue.value.currentItem as? PlayableItem.YtMedia)?.videoId
            if (!mutableFollowing.value || mutableOutOfSync.value || playing != play.videoId || alignJob?.isActive == true) return@launch
            silenced = true
            for (step in FADE_STEPS - 1 downTo 0) {
                player.setFadeGain(step.toFloat() / FADE_STEPS)
                delay(FADE_OUT_MS / FADE_STEPS)
            }
        }
    }

    /** [play]'s skipped intro and outro become the current track's skip segments, and [livePlay] shows its trim. */
    private fun armSegments(play: YmixPlay): Boolean {
        val item = player.queue.value.currentItem as? PlayableItem.YtMedia ?: return false
        if (item.videoId != play.videoId) return false
        mutableLivePlay.value = play
        val segments = listOfNotNull(
            SkipSegment(0, play.skipStartMs).takeIf { play.skipStartMs > 0 },
            SkipSegment(play.mediaEndMs, play.skipEndMs).takeIf { play.skipEndMs > 0 },
        )
        if (segments.isEmpty()) player.clearSkipSegments() else player.setSkipSegments(item, segments)
        return true
    }

    /**
     * Off the room's plays, [videoId] keeps its play's trim while it is the live song or the one sync was left on. Any
     * other song is the listener's own: [livePlay] is null and SponsorBlockCoordinator arms it like any playback.
     */
    private fun armOwn(videoId: String) {
        if (ownPlay?.videoId != videoId) ownPlay = null
        val play = listOfNotNull(ownPlay, room.state.value.now).firstOrNull { it.videoId == videoId }
        if (play != null && armSegments(play)) return
        mutableLivePlay.value = null
    }

    /**
     * Until the player's own copy of [play] plays [FADE_OUT_LEAD_MS] before its trimmed end, where its outro skip fires:
     * a listener behind the room hears theirs out. Counted from each position reported while it plays.
     */
    @OptIn(ExperimentalCoroutinesApi::class)
    private suspend fun awaitOutro(play: YmixPlay) {
        combine(
            player.status.map { status ->
                val prepared = status.state as? PlaybackState.Prepared
                prepared != null && prepared.playWhenReady && !prepared.buffering && !prepared.ended
            }.distinctUntilChanged(),
            // A position from before the call can still be the previous track's.
            player.progress.map { it.positionMs }.distinctUntilChanged().drop(1),
        ) { playing, positionMs ->
            val current = (player.queue.value.currentItem as? PlayableItem.YtMedia)?.videoId
            positionMs.takeIf { playing && current == play.videoId }
        }.transformLatest { positionMs ->
            if (positionMs != null) {
                delay(play.mediaEndMs - FADE_OUT_LEAD_MS - positionMs)
                emit(Unit)
            }
        }.first()
    }

    /**
     * Brings a silent [play] to the live position, then fades the volume in: waits until it plays and its position is
     * known, and seeks it while that is worth a little more silence. [notBefore]: the server time it waits for first.
     */
    private fun align(play: YmixPlay, notBefore: Long? = null) {
        alignJob?.cancel()
        alignJob = scope.launch {
            try {
                notBefore?.let { delay(it - room.serverNow()) }
                repeat(MAX_ALIGN_SEEKS) {
                    silentSeek(play) ?: return@launch
                    // Read again: one reading can be off, and the latency of the last jump is known once two agree.
                    withTimeoutOrNull(CONFIRM_TIMEOUT_MS) { while (!sync.confirmed) delay(POLL_MS) }
                    val seek = silentSeek(play) ?: return@launch
                    silence()
                    val early = play.skipStartMs - livePositionMs(play) - seek.latency.ms
                    if (early > 0) delay(early)
                    seek(play, seek, sync.positionMs(nowMs()))
                }
                awaitReading(play)
            } finally {
                if (silenced && isActive) fadeIn()
            }
        }
    }

    /** The seek a silent [play] is worth once its position is known; null also when it does not play in time. */
    private suspend fun silentSeek(play: YmixPlay): LiveCorrection.Seek? {
        if (!awaitReading(play)) return null
        return sync.silentSeek(sync.positionMs(nowMs()) ?: return null, livePoint(play))
    }

    /** Until [play] is the current track, playing, and [sync] knows its position; false on timeout. */
    private suspend fun awaitReading(play: YmixPlay): Boolean = withTimeoutOrNull(ALIGN_TIMEOUT_MS) {
        while (!sync.reading || !playing() || currentVideoId() != play.videoId) delay(POLL_MS)
        true
    } ?: false

    /** Seeks [play] to where live will be once the seek is done. */
    private fun seek(play: YmixPlay, seek: LiveCorrection.Seek, fromMs: Long?) {
        val live = livePositionMs(play)
        val target = (live + seek.latency.ms).coerceAtMost(play.mediaEndMs).coerceAtLeast(play.skipStartMs)
        val aheadMs = player.progress.value.let { it.bufferedPositionMs - it.positionMs }
        nudge(1f)
        player.seekTo(target)
        sync.jumped(nowMs(), fromMs, target, target - live, seek.latency)
        log?.log(
            Logger.Level.INFO,
            "ymix sync: seq=${play.seq} ${seek.driftMs}ms off, seek to live + ${target - live} " +
                "(live buffered=${seek.buffered}, ahead=$aheadMs, silent=$silenced, next seek in ${sync.seekGap})",
        )
    }

    private fun nudge(rate: Float) {
        if (sync.rate == rate) return
        sync.nudged(nowMs(), rate)
        player.setRateNudge(rate)
    }

    /** [videoId] is what the player is on from now; what was read about another track is dropped. */
    private fun track(videoId: String?) {
        sync.track(videoId)
        waiting = null
        player.setRateNudge(sync.rate)
    }

    private fun reported(positionMs: Long) {
        if (mutableOutOfSync.value) return
        val play = mutableLivePlay.value ?: return
        // Before the intro's skip is done the position says nothing.
        if (!playing() || currentVideoId() != play.videoId || positionMs < play.skipStartMs) return
        val landing = sync.reported(nowMs(), positionMs) ?: return
        val kind = when {
            landing.latency === sync.loadLatency -> "load"
            landing.latency === sync.seekLatency -> "seek"
            else -> "buffered seek"
        }
        log?.log(
            Logger.Level.INFO,
            "ymix sync: seq=${play.seq} $kind took ${landing.tookMs}ms, ${landing.errorMs}ms off its aim " +
                "(now expects ${landing.latency.ms}, spread ${landing.latency.spreadMs})",
        )
    }

    private fun playing(): Boolean {
        val prepared = player.status.value.state as? PlaybackState.Prepared ?: return false
        return prepared.playWhenReady && !prepared.buffering && !prepared.ended
    }

    private fun currentVideoId(): String? = player.queue.value.currentItem?.videoId()

    private fun nowMs(): Long = startedAt.elapsedNow().inWholeMilliseconds

    private fun livePoint(play: YmixPlay): LivePoint {
        val progress = player.progress.value
        return LivePoint(livePositionMs(play), play.mediaEndMs, progress.bufferedPositionMs, progress.durationMs)
    }

    private fun silence() {
        silenced = true
        player.setFadeGain(0f)
    }

    /** Cancellable: an alignment that replaces this one silences again and fades in itself. */
    private suspend fun fadeIn() {
        for (step in 1..FADE_STEPS) {
            player.setFadeGain(step.toFloat() / FADE_STEPS)
            delay(FADE_MS / FADE_STEPS)
        }
        silenced = false
    }

    /** `next` comes at lock-in, about 20 s before the end: the player prepares it from then, so the switch is immediate. */
    private fun queueNext(next: YmixPlay) {
        if (!currentIsLive()) return
        val queue = player.queue.value
        if (room.state.value.playlist == null && queue.items.drop(queue.currentIndex + 1).none { it.videoId() == next.videoId }) {
            player.add(listOf(next.toItem()), owner = true)
        }
        player.preloadNext()
    }

    /** The joined station's playlist from its live song on becomes the queue around the player's song, which plays on. */
    private fun arrange() {
        val state = room.state.value
        val queue = player.queue.value
        if (state.playlist == null || queue.queueId != state.roomId?.let(::queueIdOf)) return
        val current = queue.currentItem as? PlayableItem.YtMedia ?: return
        if (mutableOutOfSync.value && moveOnFrom(current)) return
        val (items, index) = playlistAround(current, at = queue.currentIndex)
        if (index != queue.currentIndex || items != queue.items) player.replaceAround(items, index)
    }

    /**
     * Out of sync on [song], which the station's playlist no longer holds: the song that followed it plays from its
     * start, or waits there when the player is paused, as when a queue loses its current item; after the last one, the
     * first. False while the playlist holds [song]. In sync the room's next `now` moves on instead.
     */
    private fun moveOnFrom(song: PlayableItem.YtMedia): Boolean {
        val state = room.state.value
        val roomId = state.roomId ?: return false
        val playlist = state.playlist?.items?.takeIf { it.isNotEmpty() } ?: return false
        if (playlist.any { it.videoId == song.videoId }) return false
        val queue = player.queue.value
        val held = playlist.mapTo(HashSet()) { it.videoId }
        val follower = (queue.items.drop(queue.currentIndex + 1) + queue.items.take(queue.currentIndex)).firstOrNull { it.videoId() in held }?.videoId()
        val items = playlist.liveFirst(state.now?.videoId, state.next?.videoId) { it.videoId }
        log?.log(Logger.Level.INFO, "ymix: ${song.videoId} left the playlist while it played out of sync, on to $follower")
        player.setQueue(
            items.map { it.toItem() },
            playIndex = items.indexOfFirst { it.videoId == follower }.coerceAtLeast(0),
            playWhenReady = player.status.value.playWhenReady,
            queueId = queueIdOf(roomId),
            origin = QueueOrigin.Single,
        )
        return true
    }

    /**
     * The joined station's playlist as the player's queue, the song on for everyone first ([liveFirst]), with [song] in
     * its place: one the playlist doesn't hold (its creator took it out while it plays for everyone) goes [at]. Without
     * a playlist, [song] and the room's next.
     */
    private fun playlistAround(song: PlayableItem.YtMedia, at: Int): Pair<List<PlayableItem>, Int> {
        val state = room.state.value
        val playlist = state.playlist?.items?.liveFirst(state.now?.videoId, state.next?.videoId) { it.videoId }
            ?: return listOfNotNull(song, state.next?.takeIf { it.videoId != song.videoId }?.toItem()) to 0
        val items = playlist.mapTo(ArrayList<PlayableItem>(playlist.size + 1)) { it.toItem() }
        val place = playlist.indexOfFirst { it.videoId == song.videoId }
        if (place >= 0) {
            items[place] = song
            return items to place
        }
        val index = at.coerceIn(0, items.size)
        items.add(index, song)
        return items to index
    }

    /** Brings a playing track back to live with what [sync] finds it worth; returns when to look again. */
    private fun correctDrift(): Long {
        if (!mutableFollowing.value || mutableBehind.value || mutableOutOfSync.value || !currentIsLive() || alignJob?.isActive == true) return DRIFT_CHECK_MS
        val state = room.state.value
        val now = state.now ?: return DRIFT_CHECK_MS
        val current = currentVideoId()
        if (current != now.videoId) {
            // The room's play is over and its next one unknown (reconnecting): the player goes on in the playlist by itself.
            if (isStation() && room.serverNow() >= now.endsAt) return DRIFT_CHECK_MS
            // A player ahead of the room reaches the locked-in next before its `now` comes; one behind it ends the last track.
            val early = current == state.next?.videoId && now.endsAt - room.serverNow() <= YmixLiveSync.FAR_MS
            if (early || playingOut(now) || nowMs() - loadedAtMs < TRACK_SETTLE_MS) return DRIFT_CHECK_MS
            log?.log(Logger.Level.INFO, "ymix sync: seq=${now.seq} playing $current while the room plays ${now.videoId}, loading it")
            load(now, force = true)
            return DRIFT_CHECK_MS
        }
        val prepared = player.status.value.state as? PlaybackState.Prepared
        if (prepared == null || !prepared.playWhenReady || prepared.ended) return DRIFT_CHECK_MS
        if (prepared.buffering) {
            val positionMs = player.progress.value.positionMs
            sync.stalledSeek(nowMs(), positionMs, livePoint(now))?.let { cutTo(now, it, positionMs) }
            return DRIFT_CHECK_MS
        }
        when (val correction = sync.correction(nowMs(), livePoint(now))) {
            is LiveCorrection.Hold -> {
                if (sync.rate != 1f) log?.log(Logger.Level.INFO, "ymix sync: seq=${now.seq} ${correction.driftMs}ms off, normal speed")
                nudge(1f)
                held(now, correction.driftMs, correction.why)
            }
            is LiveCorrection.Nudge -> {
                if (sync.rate != correction.rate) {
                    log?.log(Logger.Level.INFO, "ymix sync: seq=${now.seq} ${correction.driftMs}ms off, speed ${correction.rate} for ${correction.forMs}ms")
                }
                nudge(correction.rate)
                held(now, correction.driftMs, correction.why)
                return correction.forMs.coerceAtMost(DRIFT_CHECK_MS)
            }
            is LiveCorrection.Seek -> cutTo(now, correction, sync.positionMs(nowMs()))
        }
        return DRIFT_CHECK_MS
    }

    /** A seek into a playing track: within the buffer it is a short gap, beyond it the track is down until it plays. */
    private fun cutTo(play: YmixPlay, seek: LiveCorrection.Seek, fromMs: Long?) {
        sync.cut(nowMs())
        waiting = null
        if (!seek.buffered) silence()
        seek(play, seek, fromMs)
        if (!seek.buffered) align(play)
    }

    private fun held(play: YmixPlay, driftMs: Long, why: Wait?) {
        if (why != null && why != waiting) {
            val aheadMs = player.progress.value.let { it.bufferedPositionMs - it.positionMs }
            log?.log(Logger.Level.INFO, "ymix sync: seq=${play.seq} ${driftMs}ms off, waiting: ${why.text} (ahead=$aheadMs, seek gap ${sync.seekGap})")
        }
        waiting = why
    }

    private fun currentIsLive(): Boolean = player.queue.value.queueId?.startsWith(YMIX_QUEUE_PREFIX) == true

    /** The player's queue is the joined room's, not another room's. */
    private fun onRoomQueue(): Boolean = room.state.value.roomId?.let { player.queue.value.queueId == queueIdOf(it) } == true

    private fun isStation(): Boolean = room.state.value.roomId?.let(YmixStation::isStationId) == true

    /** Stops following the room's plays, the track, its trim and a pause kept as they are. */
    private fun leaveSync() {
        if (mutableOutOfSync.value) return
        mutableOutOfSync.value = true
        ownPlay = mutableLivePlay.value?.takeIf { it.videoId == currentVideoId() }
        alignJob?.cancel()
        alignJob = null
        fadeOutJob?.cancel()
        fadeOutJob = null
        silenced = false
        track(null)
        player.setFadeGain(1f)
        log?.log(Logger.Level.INFO, "ymix: out of sync on ${room.state.value.roomId}")
    }

    /** The media position the room is at, past the skipped intro; before it while [play] has not started. */
    private fun livePositionMs(play: YmixPlay): Long = room.serverNow() - play.startsAt + play.skipStartMs

    private companion object {
        const val DRIFT_CHECK_MS = 2_000L
        const val TRACK_SETTLE_MS = 3_000L
        const val MAX_ALIGN_SEEKS = 2
        const val ALIGN_TIMEOUT_MS = 15_000L
        const val CONFIRM_TIMEOUT_MS = 1_500L
        const val POLL_MS = 50L
        const val FADE_MS = 600L
        const val FADE_OUT_MS = 800L
        const val FADE_OUT_LEAD_MS = 1_000L
        const val FADE_STEPS = 12

        /** How long past a play's start the room's `now` for it may come before the player's own switch to it aligns it. */
        const val NOW_GRACE_MS = 2_000L

        /** Long enough that a quick trip away keeps the room's socket and state. */
        const val LEAVE_AFTER_MS = 60_000L

        /** How long [start] waits for the room's first play: a join over a slow network, a station between two plays. */
        const val START_TIMEOUT_MS = 20_000L
        const val UNKNOWN_ROOM = "unknown_room"
    }
}

internal fun queueIdOf(roomId: String): String = "$YMIX_QUEUE_PREFIX$roomId"

/**
 * A station's playlist as it plays on from now: the song on for everyone ([live]) first, the songs before it last.
 * While that song is off the playlist (its creator took it out as it plays), the one to play [next] is first.
 */
internal fun <T> List<T>.liveFirst(live: String?, next: String?, videoId: (T) -> String): List<T> {
    val start = indexOfFirst { videoId(it) == live }.takeIf { it >= 0 } ?: indexOfFirst { videoId(it) == next }
    return if (start <= 0) this else subList(start, size) + subList(0, start)
}

internal fun PlayableItem.videoId(): String? = (this as? PlayableItem.YtMedia)?.videoId

/** The player failed on play [seq] of [roomId] with [error]. */
data class LiveFailure(val roomId: String, val seq: Long, val error: PlayerError)

internal fun YmixPlay.toItem(): PlayableItem.YtMedia = PlayableItem.YtMedia(
    videoId = videoId,
    title = title,
    artist = channel,
    thumbnailUrl = ymixThumbnailUrl(videoId),
    duration = clockLabel(playableMs),
    durationMs = durationMs,
)

internal fun YmixTrack.toItem(): PlayableItem.YtMedia = PlayableItem.YtMedia(
    videoId = videoId,
    title = title,
    artist = channel,
    thumbnailUrl = ymixThumbnailUrl(videoId),
    duration = clockLabel(durationMs),
    durationMs = durationMs,
)

internal fun ymixThumbnailUrl(videoId: String): String = "https://i.ytimg.com/vi/$videoId/hqdefault.jpg"

/** m:ss, or h:mm:ss from an hour. */
internal fun clockLabel(ms: Long): String {
    val total = (ms / 1000).coerceAtLeast(0)
    val hours = total / 3600
    val minutes = (total % 3600) / 60
    val seconds = total % 60
    return if (hours > 0) {
        "$hours:${minutes.toString().padStart(2, '0')}:${seconds.toString().padStart(2, '0')}"
    } else {
        "$minutes:${seconds.toString().padStart(2, '0')}"
    }
}
