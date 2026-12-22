package io.ymusic.ymix

import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.settings.put
import io.ymusic.ymusicaccount.YmusicAccountState
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.log.Logger
import kmphttp.WebSocket
import kmphttp.WebSocketEvent
import kmphttp.WebSocketFailure
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.firstOrNull
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.flow.updateAndGet
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import okio.IOException
import projectcommon.error.TechnicalException
import projectcommon.json.arrayOrNull
import projectcommon.json.int
import projectcommon.json.intOrNull
import projectcommon.json.long
import projectcommon.json.longOrNull
import projectcommon.json.objectOrNull
import projectcommon.json.objects
import projectcommon.json.string
import projectcommon.json.stringOrNull
import kotlin.math.abs
import kotlin.random.Random
import kotlin.time.Clock
import kotlin.time.ExperimentalTime
import kotlin.time.TimeSource

/**
 * [OFFLINE]: the room never loaded and its last two tries failed; it keeps trying. [FAILED]: the live channel stopped
 * on a fault ([YmixRoomState.failure]) and waits for [YmixRoom.retryNow].
 */
enum class YmixConnection { IDLE, CONNECTING, LIVE, RECONNECTING, OFFLINE, FAILED }

/** The watched room as the live channel last described it. */
data class YmixRoomState(
    val roomId: String? = null,
    val connection: YmixConnection = YmixConnection.IDLE,
    /** A `state` for [roomId] has arrived. */
    val loaded: Boolean = false,
    val listeners: Int = 0,
    val now: YmixPlay? = null,
    val next: YmixPlay? = null,
    /** The chart's first n in [YmixChartOrder]: the rank shown is the position. Live only while the chart is viewed. */
    val top: List<YmixCandidate> = emptyList(),
    /** The songs [YmixRoom.watch] follows, by video id, as far as the room has said. */
    val watched: Map<String, YmixWatched> = emptyMap(),
    /** Oldest first, without blocked authors. Live only while the chat is viewed. */
    val chat: List<YmixChatMessage> = emptyList(),
    /** Messages this install reported: shown as hidden. */
    val reported: Set<Long> = emptySet(),
    /** Null while signed out. */
    val me: YmixMe? = null,
    /** The signed-in account's tickets on this room's songs; empty while signed out. */
    val myVotes: YmixMyVotes = YmixMyVotes(),
    /** The room's own once its `state` sent them, the defaults until then. */
    val rules: YmixRules = YmixRules.fallback(roomId),
    /**
     * The joined station (a station id joined; null for a room), kept by its ver. Its [YmixStation.now] and
     * [YmixStation.listeners] are as of that ver: the live ones are [now] and [listeners].
     */
    val station: YmixStation? = null,
    /** The joined station's playlist. Live only while it is viewed or listened to; null for a room. */
    val playlist: YmixPlaylist? = null,
    /** The service refused the join (`unknown_room`). */
    val error: String? = null,
    /** While waiting to try the live channel again: when, server clock. */
    val retryAt: Long? = null,
    /** While [connection] is FAILED: the fault's error code, for the user to report. */
    val failure: String? = null,
) {
    /**
     * The play on at [serverNow]: [now], until the last play of a station gone off air has ended. No frame says a play
     * ended, and going off air withdraws a locked-in [next] without a frame of its own.
     */
    fun playingAt(serverNow: Long): YmixPlay? = now?.takeUnless { station?.onAir == false && serverNow >= it.endsAt }
}

/**
 * A live room: [join] watches a room or a station over the live channel (one web socket per instance; switching is
 * another `join` on it), [state] is what it says, and votes / chat / reports go
 * out with the ymusic account's token. The socket reconnects with backoff when it drops, falls
 * silent for 45 s or says `bye`, and again whenever the account signs in or out.
 *
 * [serverNow] is the server clock from the protocol's ping samples, for the live play position.
 */
@OptIn(ExperimentalCoroutinesApi::class, ExperimentalTime::class)
class YmixRoom(
    private val api: YmixApi,
    private val accounts: YmusicAccounts?,
    private val settings: SettingsStore?,
    scope: CoroutineScope,
    logger: Logger?,
    /** The live channel's leaves (`https://` origins), raced before every connect; ymix stays hidden without one. */
    private val leaves: StateFlow<List<String>>,
    /** The local timeline every server time is mapped onto: monotonic, so a change of the device's clock moves nothing. */
    private val localNow: () -> Long = MONOTONIC.let { start -> { start.elapsedNow().inWholeMilliseconds } },
    /**
     * Only to notice a gap in [localNow]: the monotonic clock may stand still while the device sleeps, and the wall
     * clock moving on further than it says so ([clockGapped]). Never used as a time.
     */
    private val wallNow: () -> Long = { Clock.System.now().toEpochMilliseconds() },
) {
    private val log = logger?.fork("ymix")
    private val confined = Dispatchers.Default.limitedParallelism(1)
    private val room = MutableStateFlow<String?>(null)
    private val mutableState = MutableStateFlow(YmixRoomState())
    val state: StateFlow<YmixRoomState> = mutableState.asStateFlow()

    private val mutableMe = MutableStateFlow<YmixMe?>(null)

    /**
     * The signed-in account in or out of a room: read once ymix is on and an account is signed in (by an instance with
     * settings), then as every room `state` / `me`, vote and purchase answers it; null while signed out. Its
     * [YmixMe.canVote] is no particular room's.
     */
    val me: StateFlow<YmixMe?> = mutableMe.asStateFlow()

    private val offsetMs = MutableStateFlow(0L)

    private val enabledHere = MutableStateFlow(false)
    private val stationsHere = MutableStateFlow(false)

    /** The service's last answer to whether ymix is on, kept across launches; false until it first answers. */
    private val serviceEnabled: StateFlow<Boolean> = settings?.flow(AppSettings.ymixEnabled) ?: enabledHere.asStateFlow()

    /** The service's last answer to whether it has stations, kept across launches; false until it first answers. */
    private val serviceStations: StateFlow<Boolean> = settings?.flow(AppSettings.ymixStations) ?: stationsHere.asStateFlow()

    /** Whether ymix shows: the service has it on and has stations, and there is a leaf to watch a room over. */
    val enabled: StateFlow<Boolean> = combine(serviceEnabled, serviceStations, leaves) { on, stations, origins -> on && stations && origins.isNotEmpty() }
        .stateIn(scope, SharingStarted.Eagerly, serviceEnabled.value && serviceStations.value && leaves.value.isNotEmpty())

    private var ticket: YmixLiveTicket? = null

    /** The session token [ticket] was issued for: a ticket names its account, so a new session never reuses it. */
    private var ticketToken: String? = null

    /** The room and the last event the held state covers, for a reconnect's `since`. */
    private var resume: Pair<String, Long>? = null

    /** Confined: this install's id, which every station `join` carries so a signed-out listener counts once. */
    private var installId: String? = null

    /** What each viewer shows; the room sends a stream while any of them shows it. */
    private val viewers = MutableStateFlow<Map<Any, ViewerView>>(emptyMap())
    private val watchWanted = MutableStateFlow<List<String>>(emptyList())

    /** The socket counts as a listener of the joined room ([listen]); the service's default is true. */
    private val listening = MutableStateFlow(true)

    /** Cuts the wait before the next connect attempt short ([retryNow]). */
    private val retryKick = Channel<Unit>(Channel.CONFLATED)

    /** Confined: the chart (n + 1 held, the first [chartSize] shown), and how each viewed stream links up. */
    private val chart = SortedIndexMap<String, YmixCandidate>(YmixChartOrder)
    private var chartSize = TOP_N
    private val rankLink = StreamLink()
    private val chatLink = StreamLink()

    /** Confined: the last view the socket was told. */
    private var sentView = View(chart = false, chat = false, playlist = false, listen = true)
    private var clockSampled = false

    /** The best recent clock samples ([takeClockSample]), best first; the offset is the first one's. */
    private val clockSamples = MutableStateFlow<List<ClockSample>>(emptyList())

    /**
     * Confined: authors the signed-in account blocked since it signed in here. The service filters the account's whole
     * list from the chat it sends; this hides what was already received or in flight.
     */
    private var blocked: Set<Long> = emptySet()

    init {
        val account = accounts?.state?.map { (it as? YmusicAccountState.SignedIn)?.account?.id }?.distinctUntilChanged() ?: flowOf(null)
        scope.launch(confined) {
            var lastAccount: Any? = Unit
            var meRead: Job? = null
            combine(room.map { it != null }.distinctUntilChanged(), account) { active, id -> active to id }
                .collectLatest { (active, id) ->
                    if (id != lastAccount) {
                        // Another account's Me may carry a lower ver: drop it, and take a fresh state for this one.
                        lastAccount = id
                        resume = null
                        blocked = emptySet()
                        mutableState.update { it.copy(me = null, myVotes = YmixMyVotes()) }
                        mutableMe.value = null
                        // Started only after the reset, so its answer is never the one cleared.
                        meRead?.cancel()
                        // An instance without settings is never told the service is on: its read would wait for good.
                        meRead = if (id == null || settings == null) {
                            null
                        } else {
                            scope.launch(confined) {
                                serviceEnabled.first { it }
                                readMe()
                            }
                        }
                    }
                    if (active) connection() else mutableState.update { it.copy(connection = YmixConnection.IDLE) }
                }
        }
    }

    /** [me] before any room answers; a failure waits for the next sign-in or start, or a room's answer. */
    private suspend fun readMe() {
        val token = accounts?.sessionToken() ?: return
        val me = try {
            authed { api.me(it) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log?.log(Logger.Level.WARN, "ymix: reading the account failed", e)
            return
        }
        if (accounts.sessionToken() == token) takeMe(me)
    }

    private fun takeMe(incoming: YmixMe) {
        mutableMe.update { newer(it, incoming) }
    }

    /** The server clock now, epoch ms. */
    fun serverNow(): Long = localNow() + offsetMs.value

    /** Watches [roomId], a room or a station ([YmixStation.isStationId]); a different one starts empty until its `state` arrives. */
    fun join(roomId: String) {
        if (room.value == roomId) return
        if (mutableState.value.connection == YmixConnection.FAILED) retryKick.trySend(Unit)
        mutableState.value = YmixRoomState(roomId = roomId, connection = YmixConnection.CONNECTING, reported = mutableState.value.reported)
        room.value = roomId
    }

    /** Tries the live channel now instead of waiting out the backoff. */
    fun retryNow() {
        retryKick.trySend(Unit)
    }

    fun leave() {
        room.value = null
        mutableState.value = YmixRoomState(reported = mutableState.value.reported)
    }

    /**
     * What [viewer] shows now: the room sends the chart ([YmixRoomState.top]) while any viewer has [chart], the chat
     * while any has [chat], and a station its playlist ([YmixRoomState.playlist]) while any has [playlist] or the socket
     * listens ([listen]). All false when it is off screen or the app is in the background. With [roomId] it counts only
     * while that room is joined, so it can be set before the [join] that carries it.
     */
    fun view(viewer: Any, chart: Boolean, chat: Boolean, playlist: Boolean = false, roomId: String? = null) {
        viewers.update { current ->
            if (chart || chat || playlist) current + (viewer to ViewerView(chart, chat, playlist, roomId)) else current - viewer
        }
    }

    /**
     * Whether the socket counts as a listener of the joined room: sent in every `join`'s `view` and, when it changes, as
     * a `view`. Off, the room is watched without being heard.
     */
    fun listen(on: Boolean) {
        listening.value = on
    }

    /** The songs outside the chart to follow (search results), the first [MAX_WATCHED]; empty for none. */
    fun watch(videoIds: List<String>) {
        val ids = videoIds.distinct().take(MAX_WATCHED)
        watchWanted.value = ids
        mutableState.update { current -> if (current.watched.keys.all { it in ids }) current else current.copy(watched = current.watched.filterKeys { it in ids }) }
    }

    suspend fun rooms(): List<YmixRoomInfo> = roomList(accounts?.sessionToken()).rooms

    /** The room list; only its rooms' `canVote` depend on [token]. */
    private suspend fun roomList(token: String?): YmixRoomList {
        val list = api.rooms(token)
        enabledHere.value = list.enabled
        stationsHere.value = list.stations
        settings?.put(AppSettings.ymixEnabled, list.enabled)
        settings?.put(AppSettings.ymixStations, list.stations)
        return list
    }

    /** Asks the service whether ymix is on and has stations; its last answer is kept when this fails. */
    suspend fun checkEnabled() {
        rooms()
    }

    /**
     * Puts [amount] tickets on [videoId] in the watched room, with [meta] as the claim when the app read it. The account
     * it answers lands in [state] at once; the song's new numbers and the account's total on it come only from the live
     * channel.
     */
    suspend fun vote(videoId: String, amount: Int = 1, meta: YmixVideoMeta? = null, captchaToken: String? = null) {
        val roomId = room.value ?: throw IllegalStateException("no room joined")
        val me = authed { api.vote(it, roomId, videoId, amount, meta, captchaToken) }
        mutableState.update { current -> if (current.roomId != roomId) current else current.copy(me = newer(current.me, me)) }
        takeMe(me)
    }

    suspend fun chat(text: String, captchaToken: String? = null): YmixChatMessage {
        val roomId = room.value ?: throw IllegalStateException("no room joined")
        val message = authed { api.chat(it, roomId, text, captchaToken) }
        withContext(confined) { addChat(message) }
        return message
    }

    /**
     * The account as another call answered it (a purchase): [me], and nickname, tickets, Premium, badge, chat and the
     * purchase block in the watched room's [YmixRoomState.me]; its [YmixMe.canVote] stays the room's own.
     */
    fun applyAccount(account: YmixMe) {
        takeMe(account)
        mutableState.update { current ->
            val me = current.me ?: return@update current
            if (account.ver <= me.ver) return@update current
            current.copy(
                me = me.copy(
                    ver = account.ver,
                    nickname = account.nickname,
                    freeTicketAt = account.freeTicketAt,
                    paidTickets = account.paidTickets,
                    premium = account.premium,
                    badge = account.badge,
                    canChat = account.canChat,
                    purchaseBlocked = account.purchaseBlocked,
                ),
            )
        }
    }

    suspend fun reportMessage(message: YmixChatMessage) {
        authed { api.reportMessage(it, message.id) }
        mutableState.update { it.copy(reported = it.reported + message.id) }
    }

    /** Deletes [message], the signed-in account's own, for everyone. */
    suspend fun deleteMessage(message: YmixChatMessage) {
        authed { api.deleteMessage(it, message.id) }
        mutableState.update { current -> current.copy(chat = current.chat.filterNot { it.id == message.id }) }
    }

    /** Blocks [message]'s author for the signed-in account: the service stops sending them, and what is held goes. */
    suspend fun block(message: YmixChatMessage) {
        val userId = message.userId ?: throw IllegalStateException("message ${message.id} has no author id")
        authed { api.block(it, userId) }
        withContext(confined) {
            blocked = blocked + userId
            mutableState.update { current -> current.copy(chat = current.chat.filterNot { it.userId == userId }) }
        }
    }

    /** The live track [seq] would not play here. Best effort: the next `now` moves on either way. */
    suspend fun reportUnplayable(seq: Long) {
        val roomId = room.value ?: return
        try {
            api.reportUnplayable(accounts?.sessionToken(), roomId, seq)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log?.log(Logger.Level.WARN, "ymix: reporting seq $seq unplayable failed", e)
        }
    }

    private suspend fun <T> authed(call: suspend (token: String) -> T): T {
        val token = accounts?.sessionToken() ?: throw YmixRefusal("unauthorized", 401)
        try {
            return call(token)
        } catch (refusal: YmixRefusal) {
            if (refusal.reason == "unauthorized") accounts.sessionEnded(token)
            throw refusal
        }
    }

    /**
     * The live channel for as long as the room is watched. [connectLoop] retries only the network (an I/O failure, a
     * 502–504 to the ticket call or the upgrade: a gateway answering for the service or a server not ready, a 404 from
     * the ticket call) and the session's own refusals; anything else ends it: reported once and shown as FAILED, with
     * its own code or [LOOP_FAILURE_CODE], until [retryNow] starts a fresh one.
     */
    private suspend fun connection() {
        while (true) {
            try {
                connectLoop()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                val code = (e as? TechnicalException)?.code
                log?.captureError(if (code != null) e else TechnicalException(LOOP_FAILURE_CODE, "ymix: the live channel stopped", cause = e))
                retryKick.tryReceive()
                mutableState.update { it.copy(connection = YmixConnection.FAILED, retryAt = null, failure = code ?: LOOP_FAILURE_CODE) }
                retryKick.receive()
            }
        }
    }

    private suspend fun connectLoop() {
        var backoffMs = MIN_BACKOFF_MS
        var freshTicketRefused = false
        var failures = 0
        fun waiting(state: YmixRoomState) = when {
            state.loaded -> YmixConnection.RECONNECTING
            failures >= OFFLINE_AFTER_FAILURES -> YmixConnection.OFFLINE
            else -> YmixConnection.CONNECTING
        }
        while (true) {
            mutableState.update { it.copy(connection = waiting(it), retryAt = null, failure = null) }
            val outcome = Session()
            val token = accounts?.sessionToken()
            var retryNow = false
            try {
                if (installId == null) installId = accounts?.installId()
                val leaf = raceLeaves()
                when {
                    leaf == null -> Unit
                    token == null -> outcome.run(leaf.origin, null)
                    else -> when (val authorization = liveAuthorization(token)) {
                        null -> log?.log(Logger.Level.WARN, "ymix: the live ticket call answered 404")
                        else -> outcome.run(leaf.origin, authorization)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: WebSocketFailure) {
                log?.log(Logger.Level.WARN, "ymix: live channel upgrade refused", e)
                when {
                    // A gateway with the service away (a deploy, a restart): retried like the network.
                    e.code in YmixGatewayFailure.STATUSES -> Unit
                    e.code != 401 || token == null -> throw e
                    // An expired ticket, not an ended session: the next attempt takes a new one at once.
                    // Once only: a fresh ticket refused too means the leaf can't read tickets, and backing off applies.
                    else -> {
                        ticket = null
                        retryNow = !freshTicketRefused
                        freshTicketRefused = true
                    }
                }
            } catch (e: YmixGatewayFailure) {
                log?.log(Logger.Level.WARN, "ymix: the live ticket call failed", e)
            } catch (refusal: YmixRefusal) {
                when {
                    // The service away or not ready yet (`unavailable`): retried like the network.
                    refusal.status in YmixGatewayFailure.STATUSES -> log?.log(Logger.Level.WARN, "ymix: the live ticket call failed", refusal)
                    // The live ticket's call ended a dead session already; signing out restarts this loop anonymously.
                    refusal.reason != "unauthorized" -> throw refusal
                }
            } catch (e: IOException) {
                log?.log(Logger.Level.WARN, "ymix: live channel failed", e)
            }
            val lasted = outcome.lasted()
            if (!clockSampled) sampleClockOverRest()
            if (outcome.opened) freshTicketRefused = false
            failures = if (outcome.opened) 0 else failures + 1
            backoffMs = if (lasted || retryNow) MIN_BACKOFF_MS else (backoffMs * 2).coerceAtMost(MAX_BACKOFF_MS)
            val wait = outcome.byeRetryMs
                ?: if (lasted) Random.nextLong(RECONNECT_MIN_MS, RECONNECT_MAX_MS + 1) else Random.nextLong(backoffMs / 2, backoffMs + 1)
            retryKick.tryReceive()
            mutableState.update { state ->
                val connection = if (state.loaded || outcome.opened) YmixConnection.RECONNECTING else waiting(state)
                state.copy(connection = connection, retryAt = serverNow() + wait)
            }
            withTimeoutOrNull(wait) { retryKick.receive() }
        }
    }

    /**
     * `GET /v1/ymix/time` to every leaf at once, once there is one: the first to answer takes the socket, its answer a
     * clock sample, and the rest are cancelled. Null when none answered.
     */
    private suspend fun raceLeaves(): LeafAnswer? {
        val origins = leaves.first { it.isNotEmpty() }
        val winner = channelFlow {
            for (origin in origins) {
                launch {
                    val sentAt = localNow()
                    val serverAt = try {
                        api.time(origin)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        val leafLog = log?.fork("leaf", mapOf("origin" to origin))
                        leafLog?.log(Logger.Level.WARN, "ymix: a leaf's time call failed", e)
                        return@launch
                    }
                    send(LeafAnswer(origin, sentAt, serverAt))
                }
            }
        }.firstOrNull() ?: return null
        takeClockSample(winner.sentAt, winner.serverAt)
        return winner
    }

    /** [origin]'s `time` answer, sent at [sentAt] local, [serverAt] in it. */
    private class LeafAnswer(val origin: String, val sentAt: Long, val serverAt: Long)

    /**
     * The upgrade's `Authorization` for [token]'s session: a live ticket (fetched again when it is within a minute of
     * [YmixLiveTicket.expiresAt]); null when the ticket call answered 404. Leaves take no session token, so none is
     * ever sent in its place. A refused ticket call (`unauthorized`) ends the session like any other call.
     */
    private suspend fun liveAuthorization(token: String): String? {
        val held = ticket?.takeIf { ticketToken == token && it.expiresAt - serverNow() > TICKET_MARGIN_MS }
        val fresh = held ?: authed { api.liveTicket(it) }.also {
            ticket = it
            ticketToken = token
        }
        return fresh?.let { "$TICKET_SCHEME${it.ticket}" }
    }

    /** One web socket: open, join, read until it closes, fails or falls silent. */
    private inner class Session {
        var opened = false
        var byeRetryMs: Long? = null
        private var openedAt = 0L
        private var socket: WebSocket? = null
        private var joined: String? = null
        private var joinView = View(chart = false, chat = false, playlist = false, listen = true)
        private var lastHeard = localNow()
        private var lastSent = localNow()

        /** Where [localNow] and [wallNow] stood when the last ping batch ended; null while one runs. */
        private var clockMark: Pair<Long, Long>? = null
        private lateinit var scope: CoroutineScope

        /** A join awaits its `state`: room frames before it belong to the previous room or are in that state. */
        private var awaitingState = false

        suspend fun run(origin: String, authorization: String?) = coroutineScope {
            scope = this
            val reader = launch {
                api.live(origin, authorization).collect { event ->
                    lastHeard = localNow()
                    when (event) {
                        is WebSocketEvent.Open -> {
                            opened = true
                            openedAt = localNow()
                            socket = event.webSocket
                            room.value?.let { roomId -> sendJoin(roomId, since = resumeFrom(roomId)) }
                            // Not a child of the reader: a cleanly closed socket must end the reader at once.
                            scope.launch { clockBatch() }
                        }
                        is WebSocketEvent.Text -> onMessage(event.text)
                        else -> Unit
                    }
                }
            }
            launch {
                room.filterNotNull().collect { roomId -> if (socket != null && roomId != joined) sendJoin(roomId) }
            }
            launch {
                combine(viewers, listening) { current, listen -> current to listen }.collect { (current, listen) ->
                    val roomId = joined ?: return@collect
                    val view = wantedView(current, roomId, listen)
                    if (socket != null && view != sentView) sendView(view)
                }
            }
            launch {
                watchWanted.drop(1).collect { ids -> if (socket != null && joined?.let(YmixStation::isStationId) == false) sendWatch(ids) }
            }
            launch {
                while (true) {
                    delay(WATCHDOG_TICK_MS)
                    if (clockGapped()) {
                        scope.launch { clockBatch() }
                    } else if (localNow() - lastSent > KEEPALIVE_MS) {
                        send(ping())
                    }
                    if (localNow() - lastHeard > SILENCE_MS) {
                        log?.log(Logger.Level.WARN, "ymix: live channel silent for ${SILENCE_MS / 1000} s")
                        reader.cancel()
                        break
                    }
                }
            }
            reader.join()
            coroutineContext.cancelChildren()
        }

        /** The socket stayed open [LASTED_MS] or longer: the backoff starts over. */
        fun lasted(): Boolean = opened && localNow() - openedAt >= LASTED_MS

        /**
         * The held state's last event when it can resume on [roomId]: every stream the view turns on must already be
         * linked, or the replay would leave it without a `chart` / `chatTail` to start from.
         */
        private fun resumeFrom(roomId: String): Long? {
            val (resumeRoom, ev) = resume ?: return null
            if (resumeRoom != roomId || !mutableState.value.loaded) return null
            val view = wantedView(viewers.value, roomId, listening.value)
            if (view.chart && (!sentView.chart || rankLink.awaiting)) return null
            if (view.chat && (!sentView.chat || chatLink.awaiting)) return null
            return ev
        }

        /**
         * Joins [roomId] with the current view. With [since] (a reconnect to the room the held state is for) the
         * service replays what was missed, or sends a fresh `state` when it no longer has those events; either applies.
         */
        private fun sendJoin(roomId: String, since: Long? = null) {
            joined = roomId
            awaitingState = since == null
            val station = YmixStation.isStationId(roomId)
            val view = wantedView(viewers.value, roomId, listening.value)
            joinView = view
            sentView = view
            if (since == null) {
                rankLink.reset()
                chatLink.reset()
            } else {
                mutableState.update { it.copy(connection = YmixConnection.LIVE) }
            }
            send(
                buildJsonObject {
                    put("t", JsonPrimitive("join"))
                    put("room", JsonPrimitive(roomId))
                    put("view", buildJsonObject { putView(view, station) })
                    if (station) installId?.let { put("install", JsonPrimitive(it)) }
                    since?.let { put("since", JsonPrimitive(it)) }
                    if (since != null) mutableState.value.playlist?.let { put("pver", JsonPrimitive(it.pver)) }
                },
            )
            if (!station) watchWanted.value.takeIf { it.isNotEmpty() }?.let(::sendWatch)
        }

        /** Tells the room what the screen shows; a stream turned on (or relinked) waits for its `chart` / `chatTail`. */
        private fun sendView(view: View, relinkChart: Boolean = false, relinkChat: Boolean = false) {
            if (view.chart != sentView.chart || relinkChart) rankLink.reset()
            if (view.chat != sentView.chat || relinkChat) chatLink.reset()
            sentView = view
            val station = joined?.let(YmixStation::isStationId) == true
            send(buildJsonObject { put("t", JsonPrimitive("view")); putView(view, station) })
        }

        /** A station's view is `playlist` and `chat`, a room's `chart` and `chat`; both say whether the socket `listen`s. */
        private fun JsonObjectBuilder.putView(view: View, station: Boolean) {
            if (station) put("playlist", JsonPrimitive(view.playlist)) else put("chart", JsonPrimitive(view.chart))
            put("chat", JsonPrimitive(view.chat))
            put("listen", JsonPrimitive(view.listen))
        }

        private fun sendWatch(ids: List<String>) {
            send(buildJsonObject { put("t", JsonPrimitive("watch")); put("ids", JsonArray(ids.map { JsonPrimitive(it) })) })
        }

        /** A frame of a stream missed one: the view again brings a fresh `chart` / `chatTail`. */
        private fun relink(stream: String, ev: Long, previous: Long) {
            log?.log(Logger.Level.WARN, "ymix: $stream frame $ev follows $previous, a frame is missing; asking for the view again")
            sendView(sentView, relinkChart = stream == "rank", relinkChat = stream == "chat")
        }

        private fun noteEvent(ev: Long?) {
            val roomId = joined ?: return
            if (ev == null) return
            val held = resume
            if (held == null || held.first != roomId || ev > held.second) resume = roomId to ev
        }

        /**
         * [CLOCK_SAMPLES] pings at once, when the socket opens and after a [clockGapped]; between batches the keepalive's
         * pongs are the clock samples.
         */
        private suspend fun clockBatch() {
            repeat(CLOCK_SAMPLES) { index ->
                if (index > 0) delay(CLOCK_SAMPLE_GAP_MS)
                send(ping())
            }
            clockMark = localNow() to wallNow()
        }

        /** The monotonic clock fell behind the wall clock since the last batch (the device slept): the held samples go. */
        private fun clockGapped(): Boolean {
            val (local, wall) = clockMark ?: return false
            val gap = (wallNow() - wall) - (localNow() - local)
            if (abs(gap) <= CLOCK_GAP_MS) return false
            log?.log(Logger.Level.INFO, "ymix: the local clock lost ${gap}ms against the wall clock, measuring again")
            clockSamples.value = emptyList()
            clockMark = null
            return true
        }

        private fun ping(): JsonObject = buildJsonObject {
            put("t", JsonPrimitive("ping"))
            put("c", JsonPrimitive(localNow()))
        }

        private fun send(message: JsonObject) {
            socket?.send(message.toString())
            lastSent = localNow()
        }

        private fun onMessage(text: String) {
            val failure = try {
                handle(Json.parseToJsonElement(text).jsonObject)
                return
            } catch (e: IllegalArgumentException) {
                e
            } catch (e: IllegalStateException) {
                e
            }
            log?.log(Logger.Level.WARN, "ymix: live message skipped", TechnicalException("E94006", "ymix live message off contract (${text.length} chars)", cause = failure))
        }

        /** Room frames apply only once the joined room's `state` is in. */
        private fun inRoom(): Boolean = !awaitingState && joined == room.value

        /** A frame naming its `room` applies when that is the joined room, whether or not its `state` is in yet. */
        private fun forRoom(message: JsonObject): Boolean = message.string("room").let { it == joined && it == room.value }

        private fun handle(message: JsonObject) {
            when (message.stringOrNull("t")) {
                "pong" -> onPong(message.long("c"), message.long("s"))
                "state" -> onState(message)
                "now" -> if (inRoom()) onNow(message.play(), message.longOrNull("ev"))
                "next" -> if (inRoom()) onNext(message.play(), message.longOrNull("ev"))
                "chart" -> if (inRoom()) onChart(message)
                "rank" -> if (inRoom()) onRank(message)
                "watched" -> if (inRoom()) onWatched(message.arrayOrNull("c") ?: error("no c"))
                "station" -> if (inRoom()) onStation(message.station(), message.longOrNull("ev"))
                "playlist" -> if (inRoom()) onPlaylist(message.playlist())
                "listeners" -> if (inRoom()) {
                    val count = message.int("n")
                    mutableState.update { it.copy(listeners = count) }
                }
                "me" -> if (!awaitingState) {
                    val me = message.me()
                    mutableState.update { it.copy(me = newer(it.me, me)) }
                    takeMe(me)
                }
                "me.votes.init" -> if (forRoom(message)) {
                    val songs = message.songTickets().filter { it.tickets > 0 }.distinctBy { it.videoId }.take(YmixMyVotes.MAX)
                    mutableState.update { it.copy(myVotes = YmixMyVotes(songs)) }
                }
                "me.votes.append" -> if (forRoom(message)) {
                    val songs = message.songTickets()
                    mutableState.update { current -> current.copy(myVotes = songs.fold(current.myVotes) { votes, song -> votes.with(song.videoId, song.tickets) }) }
                }
                "me.votes.drop" -> if (forRoom(message)) {
                    val videoIds = (message.arrayOrNull("v") ?: error("no v")).let { ids -> List(ids.size, ids::string) }
                    mutableState.update { it.copy(myVotes = it.myVotes.without(videoIds)) }
                }
                "chatTail" -> if (inRoom()) {
                    val chat = message.chatList("chat")
                    chatLink.baseline(message.longOrNull("ev"))
                    mutableState.update { it.copy(chat = chat) }
                }
                "chat" -> if (inRoom() && linked(chatLink, "chat", message)) {
                    addChat(message.chatMessage())
                    chatLink.applied(message.long("ev"))
                }
                "chatHide" -> if (inRoom() && linked(chatLink, "chat", message)) {
                    val id = message.long("id")
                    mutableState.update { current -> current.copy(chat = current.chat.filterNot { it.id == id }) }
                    chatLink.applied(message.long("ev"))
                }
                "bye" -> {
                    byeRetryMs = message.longOrNull("retryMs") ?: MIN_BACKOFF_MS
                    socket?.close(NORMAL_CLOSURE, null)
                }
                "error" -> {
                    val reason = message.string("error")
                    log?.log(Logger.Level.WARN, "ymix: live channel refused a message: $reason")
                    if (reason == "unknown_room") mutableState.update { it.copy(error = reason, loaded = true) }
                }
            }
        }

        /** True when [message] (with `ev` and `p`) is the next frame of [link]'s stream; a missed frame relinks it. */
        private fun linked(link: StreamLink, stream: String, message: JsonObject): Boolean {
            val ev = message.long("ev")
            val previous = message.long("p")
            noteEvent(ev)
            return when (link.take(ev, previous)) {
                StreamLink.Take.APPLY -> true
                StreamLink.Take.SKIP -> false
                StreamLink.Take.GAP -> {
                    relink(stream, ev, previous)
                    false
                }
            }
        }

        private fun onState(message: JsonObject) {
            val roomId = message.string("room")
            if (roomId != room.value || roomId != joined) return
            if (!clockSampled) offsetMs.value = message.long("serverNow") - localNow()
            val ev = message.longOrNull("ev")
            val entries = message.arrayOrNull("c")
            chart.clear()
            val changes = if (entries != null) {
                chartSize = message.intOrNull("n") ?: chartSize
                applyChart(entries).also { rankLink.baseline(ev) }
            } else {
                rankLink.reset()
                null
            }
            val chat = message.arrayOrNull("chat")?.let { message.chatList("chat") }
            if (chat != null) chatLink.baseline(ev) else chatLink.reset()
            val me = message.objectOrNull("me")?.me()
            val rules = message.objectOrNull("rules")?.rules()
            val station = message.objectOrNull("station")?.station()?.takeIf { it.id == roomId }
            val playlist = message.objectOrNull("playlist")?.playlist()
            val top = chartTop()
            mutableState.update { current ->
                current.copy(
                    roomId = roomId,
                    connection = YmixConnection.LIVE,
                    loaded = true,
                    error = null,
                    listeners = message.intOrNull("listeners") ?: current.listeners,
                    now = message.objectOrNull("now")?.play(),
                    next = message.objectOrNull("next")?.play(),
                    top = top,
                    watched = current.watched.merged(changes?.watched),
                    chat = chat.orEmpty(),
                    me = if (me != null && current.me != null && current.me.ver > me.ver) current.me else me,
                    myVotes = current.myVotes.without(changes?.ended.orEmpty()),
                    rules = rules ?: current.rules,
                    station = station?.let { newer(current.station, it) },
                    playlist = playlist,
                )
            }
            me?.let(::takeMe)
            awaitingState = false
            resume = ev?.let { roomId to it }
            // A view the join asked for but the state left out: ask again rather than stay without it.
            val missingChart = joinView.chart && sentView.chart && entries == null
            val missingChat = joinView.chat && sentView.chat && chat == null
            val missingPlaylist = YmixStation.isStationId(roomId) && joinView.takesPlaylist && sentView.takesPlaylist && playlist == null
            if (missingChart || missingChat || missingPlaylist) {
                log?.log(Logger.Level.WARN, "ymix: state without the viewed chart / chat / playlist; asking for the view again")
                sendView(sentView, relinkChart = missingChart, relinkChat = missingChat)
            }
        }

        private fun onNow(play: YmixPlay, ev: Long?) {
            noteEvent(ev)
            val held = mutableState.value.now
            if (held != null && play.seq <= held.seq) return
            val top = if (chart.remove(play.videoId) != null) chartTop() else null
            mutableState.update { current ->
                current.copy(
                    now = play,
                    next = current.next?.takeIf { it.seq > play.seq },
                    top = top ?: current.top,
                    myVotes = current.myVotes.without(listOf(play.videoId)),
                )
            }
        }

        /** A `station` frame: an event of the room's stream, kept when its ver is above the held one. */
        private fun onStation(station: YmixStation, ev: Long?) {
            noteEvent(ev)
            if (station.id != joined) return
            mutableState.update { current -> current.copy(station = newer(current.station, station)) }
        }

        /** A locked-in `next` whose video [playlist] no longer holds was withdrawn; no frame of its own says so. */
        private fun onPlaylist(playlist: YmixPlaylist) {
            mutableState.update { state ->
                state.copy(playlist = playlist, next = state.next?.takeIf { next -> playlist.items.any { it.videoId == next.videoId } })
            }
        }

        private fun onNext(play: YmixPlay, ev: Long?) {
            noteEvent(ev)
            val current = mutableState.value
            if (current.now != null && play.seq <= current.now.seq) return
            if (current.next != null && play.seq < current.next.seq) return
            // Lock-in ends the song's round: its votes are no one's any more.
            mutableState.update { state -> state.copy(next = play, myVotes = state.myVotes.without(listOf(play.videoId))) }
        }

        private fun onChart(message: JsonObject) {
            val ev = message.longOrNull("ev")
            noteEvent(ev)
            chartSize = message.int("n")
            chart.clear()
            val changes = applyChart(message.arrayOrNull("c") ?: error("no c"))
            rankLink.baseline(ev)
            publishChart(changes)
        }

        private fun onRank(message: JsonObject) {
            if (!linked(rankLink, "rank", message)) return
            val changes = applyChart(message.arrayOrNull("c") ?: error("no c"))
            rankLink.applied(message.long("ev"))
            publishChart(changes)
        }

        private fun publishChart(changes: ChartChanges) {
            val top = chartTop()
            mutableState.update {
                it.copy(top = top, watched = it.watched.merged(changes.watched), myVotes = it.myVotes.without(changes.ended.orEmpty()))
            }
        }

        /** `watched` entries `[videoId, score, at, ver, cooldownUntil]`, newer than the held ones, for songs still watched. */
        private fun onWatched(entries: JsonArray) {
            val ids = watchWanted.value
            val changes = HashMap<String, YmixWatched>()
            for (element in entries) {
                val entry = element as? JsonArray ?: error("watched entry not an array")
                val videoId = entry.string(0)
                if (videoId !in ids) continue
                val cooldownUntil = entry.longOrNull(4)?.takeIf { it > 0 }
                changes[videoId] = YmixWatched(entry.int(1), entry.long(3), cooldownUntil, known = entry.longOrNull(5) != 0L)
            }
            if (changes.isNotEmpty()) mutableState.update { it.copy(watched = it.watched.merged(changes)) }
        }

        private fun onPong(sentAt: Long, serverAt: Long) = takeClockSample(sentAt, serverAt)
    }

    /**
     * Applies `chart` / `rank` entries in order: `[videoId, score, at, ver, title, channel, durationMs]` for a song
     * entering the chart, `[videoId, score, at, ver]` for one held. An entry whose ver isn't above the held one, or a
     * short one for a song not held, is skipped; score 0 drops the song. Trims to n + 1.
     */
    private fun applyChart(entries: JsonArray): ChartChanges {
        val watching = watchWanted.value
        var watched: HashMap<String, YmixWatched>? = null
        var ended: HashSet<String>? = null
        for (element in entries) {
            val entry = element as? JsonArray ?: error("chart entry not an array")
            val videoId = entry.string(0)
            val score = entry.int(1)
            val at = entry.long(2)
            val ver = entry.long(3)
            val held = chart[videoId]
            if (held != null && ver <= held.ver) continue
            // Score 0 is a round's end (played, removed, blocklisted), and a cooldown keeps a new round's vote behind it.
            if (score == 0) (ended ?: HashSet<String>().also { ended = it }).add(videoId)
            val whole = entry.size >= WHOLE_ENTRY_SIZE
            if (held == null && !whole) continue
            when {
                score == 0 -> chart.remove(videoId)
                whole -> chart.put(videoId, YmixCandidate(videoId, entry.string(4), entry.stringOrEmpty(5), entry.long(6), score, at, ver))
                held != null -> chart.put(videoId, held.copy(score = score, at = at, ver = ver))
            }
            if (watching.isNotEmpty() && videoId in watching) {
                (watched ?: HashMap<String, YmixWatched>().also { watched = it })[videoId] = YmixWatched(score, ver, cooldownUntil = null)
            }
        }
        chart.trim(chartSize + 1)
        return ChartChanges(watched, ended)
    }

    /** What applied `chart` / `rank` entries say beyond the chart: the watched songs' numbers, the songs whose round ended. */
    private class ChartChanges(val watched: Map<String, YmixWatched>?, val ended: Set<String>?)

    private fun chartTop(): List<YmixCandidate> = List(minOf(chartSize, chart.size)) { chart.valueAt(it) }

    /** The protocol's fallback without a socket: the best of a few `GET /v1/ymix/time` samples. */
    private suspend fun sampleClockOverRest() {
        repeat(CLOCK_SAMPLES) {
            try {
                val sentAt = localNow()
                takeClockSample(sentAt, api.time(origin = null))
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                log?.log(Logger.Level.WARN, "ymix: clock sample failed", e)
                return
            }
        }
    }

    /**
     * One offset sample (sent at [sentAt] local, the server's [serverAt] in the answer) joins the kept ones. Each sample is
     * as good as its error bound: half its round trip, plus how far the clocks may have drifted apart since it was taken
     * ([CLOCK_DRIFT_PER_MS]). The best [CLOCK_SAMPLES_KEPT] under [CLOCK_SAMPLE_MAX_AGE_MS] are kept, and the offset is
     * the best one's: a worse sample never replaces a better one until that one has aged.
     */
    private fun takeClockSample(sentAt: Long, serverAt: Long) {
        val now = localNow()
        val rtt = now - sentAt
        if (rtt < 0) return
        val sample = ClockSample(offsetMs = serverAt - (sentAt + rtt / 2), rttMs = rtt, takenAt = now)
        val kept = clockSamples.updateAndGet { samples ->
            (samples + sample)
                .filter { now - it.takenAt <= CLOCK_SAMPLE_MAX_AGE_MS }
                .sortedBy { it.errorBoundMs(now) }
                .take(CLOCK_SAMPLES_KEPT)
        }
        kept.firstOrNull()?.let {
            offsetMs.value = it.offsetMs
            clockSampled = true
        }
    }

    private class ClockSample(val offsetMs: Long, val rttMs: Long, val takenAt: Long) {
        fun errorBoundMs(now: Long): Double = rttMs / 2.0 + (now - takenAt) * CLOCK_DRIFT_PER_MS
    }

    private fun addChat(message: YmixChatMessage) {
        if (message.userId != null && message.userId in blocked) return
        mutableState.update { current ->
            if (current.chat.any { it.id == message.id }) current else current.copy(chat = (current.chat + message).takeLast(MAX_CHAT))
        }
    }

    private fun JsonObject.chatList(key: String): List<YmixChatMessage> =
        objects(key).map { it.chatMessage() }.filterNot { it.userId in blocked }.takeLast(MAX_CHAT)

    private data class View(val chart: Boolean, val chat: Boolean, val playlist: Boolean, val listen: Boolean) {
        /** A station sends its playlist to a screen showing it and to a listener. */
        val takesPlaylist: Boolean get() = playlist || listen
    }

    /** What one viewer shows, of [roomId] only when set. */
    private data class ViewerView(val chart: Boolean, val chat: Boolean, val playlist: Boolean, val roomId: String?)

    /** What the viewers want of [roomId], with [listen]: a station has no chart, a room no playlist. */
    private fun wantedView(viewers: Map<Any, ViewerView>, roomId: String, listen: Boolean): View {
        val station = YmixStation.isStationId(roomId)
        val views = viewers.values.filter { it.roomId == null || it.roomId == roomId }
        return View(
            chart = !station && views.any { it.chart },
            chat = views.any { it.chat },
            playlist = station && views.any { it.playlist },
            listen = listen,
        )
    }

    /** How the frames of one viewed stream (`rank`, or `chat` with `chatHide`) chain up through their `p`. */
    private class StreamLink {
        enum class Take { APPLY, SKIP, GAP }

        /** Nothing to start from (no `state`, `chart` or `chatTail` since the stream was turned on or missed a frame). */
        var awaiting = true
            private set

        /** The last event the held copy covers; null when unknown. */
        private var last: Long? = null

        /** [last] is the stream's own previous frame, not a snapshot's. */
        private var exact = false

        fun reset() {
            awaiting = true
        }

        /** A snapshot covering events up to [ev]: a frame after it may link to any event it covers. */
        fun baseline(ev: Long?) {
            awaiting = false
            last = ev
            exact = false
        }

        fun take(ev: Long, previous: Long): Take {
            if (awaiting) return Take.SKIP
            val covered = last
            val take = when {
                covered != null && ev <= covered -> Take.SKIP
                exact -> if (previous == covered) Take.APPLY else Take.GAP
                covered == null || previous <= covered -> Take.APPLY
                else -> Take.GAP
            }
            if (take == Take.GAP) awaiting = true
            return take
        }

        fun applied(ev: Long) {
            last = ev
            exact = true
        }
    }

    private companion object {
        /** Each wait is a random time from half the backoff to all of it: a leaf's sockets dropping together spread out. */
        const val MIN_BACKOFF_MS = 1_000L
        const val MAX_BACKOFF_MS = 30_000L

        /** The first wait after a socket that lasted, at random in this range; a `bye`'s `retryMs` stands instead. */
        const val RECONNECT_MIN_MS = 500L
        const val RECONNECT_MAX_MS = 5_000L

        /** A socket open this long starts the backoff over; one dropped sooner keeps backing off. */
        const val LASTED_MS = 30_000L
        const val OFFLINE_AFTER_FAILURES = 2
        const val LOOP_FAILURE_CODE = "E94012"
        const val SILENCE_MS = 45_000L
        const val WATCHDOG_TICK_MS = 5_000L

        /** The server drops a socket it heard nothing from for a while, so one that sent nothing for this long pings (its pong also answers a silent channel). */
        const val KEEPALIVE_MS = 25_000L
        const val CLOCK_SAMPLES = 5
        const val CLOCK_SAMPLE_GAP_MS = 250L
        const val CLOCK_GAP_MS = 1_000L
        const val CLOCK_SAMPLES_KEPT = 8
        const val CLOCK_SAMPLE_MAX_AGE_MS = 15 * 60_000L

        /** How fast two device clocks may part: 50 parts per million, a phone crystal's worst. */
        const val CLOCK_DRIFT_PER_MS = 50e-6
        val MONOTONIC = TimeSource.Monotonic.markNow()
        const val MAX_CHAT = 200
        const val NORMAL_CLOSURE = 1000
        const val TOP_N = 30
        const val MAX_WATCHED = 30
        const val WHOLE_ENTRY_SIZE = 7

        const val TICKET_SCHEME = "Ticket "

        /** A held live ticket this close to its expiry is replaced before a connect. */
        const val TICKET_MARGIN_MS = 60_000L
    }
}

/** A `me.votes.*` frame's `v`: `[[videoId, tickets], …]`, each total the account's on that song this round. */
private fun JsonObject.songTickets(): List<YmixSongTickets> = (arrayOrNull("v") ?: error("no v")).map { element ->
    val pair = element as? JsonArray ?: error("song tickets not a pair")
    YmixSongTickets(pair.string(0), pair.int(1))
}

private fun newer(held: YmixMe?, incoming: YmixMe): YmixMe = if (held == null || incoming.ver > held.ver) incoming else held

private fun newer(held: YmixStation?, incoming: YmixStation): YmixStation =
    if (held == null || held.id != incoming.id || incoming.ver > held.ver) incoming else held

/** A `playlist` frame's (or `state.playlist`'s) `{pver, items}`. */
private fun JsonObject.playlist(): YmixPlaylist =
    YmixPlaylist(long("pver"), (arrayOrNull("items") ?: error("no items")).map { (it as? JsonObject ?: error("playlist item not an object")).track() })

/** [changes] over the held songs, each only when newer than the one held. */
private fun Map<String, YmixWatched>.merged(changes: Map<String, YmixWatched>?): Map<String, YmixWatched> {
    if (changes.isNullOrEmpty()) return this
    val merged = HashMap(this)
    for ((videoId, change) in changes) {
        val held = merged[videoId]
        if (held == null || change.ver > held.ver) merged[videoId] = change
    }
    return merged
}
