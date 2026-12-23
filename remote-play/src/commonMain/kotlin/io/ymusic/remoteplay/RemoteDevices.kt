package io.ymusic.remoteplay

import kmpcommon.log.Logger
import kmpcommon.log.debug
import kmpcommon.log.info
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.getAndUpdate
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.joinAll
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import okio.ByteString
import okio.ByteString.Companion.toByteString
import okio.IOException
import projectcommon.error.TechnicalException
import projectcommon.error.errorCode
import projectcommon.error.isEnvironmental
import projectcommon.log.captureUnlessEnvironmental
import kotlin.concurrent.Volatile
import kotlin.coroutines.coroutineContext
import kotlin.random.Random

/** Why a controlled device is out of reach; the connection is tried again after a backoff. */
enum class RemoteLostReason {
    /** A connection that was up broke. */
    Dropped,

    /** Neither the local network nor the relay got through. */
    Unreachable,

    /** The device no longer publishes itself: it was switched off, signed out, or stopped allowing control. */
    DeviceOff,

    /** The device answered but the handshake failed: what it sent is not this protocol. */
    Refused,

    /** The device's app is too old for this one: no wire version in common. It is not tried again until it changes. */
    UpdateDevice,

    /** This app is too old for the device's: no wire version in common. */
    UpdateThis,

    /**
     * Another device controls it ([RemoteConnection.Lost.controller] names that one), took it over with this device's
     * id, or it plays on another device itself ([RemoteConnection.Lost.playingOn] names that one). It is not tried
     * again.
     */
    Taken,
}

private fun RemoteVersionGap.lostReason() = when (this) {
    RemoteVersionGap.PeerTooOld -> RemoteLostReason.UpdateDevice
    RemoteVersionGap.ThisTooOld -> RemoteLostReason.UpdateThis
}

/**
 * One crash record per run for failures that come back at every try or poll: the first that is not environmental is
 * captured, the rest are warnings.
 */
private class CaptureOnce {
    @Volatile
    private var captured = false

    fun report(log: Logger?, error: Exception, message: String) {
        if (captured) {
            log?.log(Logger.Level.WARN, message, error)
        } else {
            log?.captureUnlessEnvironmental(error, message)
            captured = !error.isEnvironmental()
        }
    }
}

/** Where this device stands with the device it controls. */
sealed interface RemoteConnection {
    /** Not in the mode. */
    data object Off : RemoteConnection

    /** Trying the device's local addresses; the relay is asked at the same time. */
    data class ConnectingLan(val device: RemoteDevice) : RemoteConnection

    /** The local network gave nothing: waiting for the device to come to the relay, which it does within its poll (30 s). */
    data class WaitingForDevice(val device: RemoteDevice) : RemoteConnection

    data class ConnectedLan(val device: RemoteDevice) : RemoteConnection

    data class ConnectedRelay(val device: RemoteDevice) : RemoteConnection

    /**
     * Out of reach; tried again [retryInMs] from when this was published, never when [reason] is
     * [RemoteLostReason.Taken] (0 then). [code] is a failure's code when it has one; [controller] is the name of the
     * device that took it, when it gave one; [playingOn] the device it plays on itself, when that is why it turned
     * this one away.
     */
    data class Lost(
        val device: RemoteDevice,
        val reason: RemoteLostReason,
        val code: String?,
        val retryInMs: Long,
        val controller: String? = null,
        val playingOn: String? = null,
    ) : RemoteConnection
}

/**
 * Remote play's two ends against the device records and relay of one ymusic account service.
 *
 * The playing end ([publish], a TV or desktop): publishes this device's record every poll, listens on the local
 * network, joins the relay pairs phones ask for, and hands every controller to a [RemoteHost]. Its only work while
 * nobody controls it is that poll.
 *
 * The controlling end (a phone, or a computer playing on a TV): [list] the account's devices, [connect] to one and
 * [leave] it; [connection] says where that stands and [player] is the device as a [io.ymusic.player.Player]. A
 * connection tries every local address and the relay at once and keeps the first to finish its handshake; a lost one
 * is tried again with a backoff, from the device's fresh record, until [leave], unless the device turns it away
 * ([RemoteLostReason.Taken]).
 *
 * [sessionToken] is the account's session, null while signed out; [sessionEnded] hears a token the service refused.
 * [scope] carries the controlling end's work.
 */
class RemoteDevices(
    private val api: RemoteDevicesApi,
    private val sessionToken: () -> String?,
    private val sessionEnded: suspend (token: String) -> Unit,
    private val scope: CoroutineScope,
    logger: Logger?,
    /** What this device calls itself to a device it controls. */
    private val controllerName: () -> String? = { null },
    /** What tells this device apart to a device it controls: the same at every connection of this install. */
    private val controllerId: suspend () -> String? = { null },
    private val clockMs: () -> Long = ::monotonicMs,
) {
    private val log = logger?.fork("remote-play")

    private val mutableConnection = MutableStateFlow<RemoteConnection>(RemoteConnection.Off)
    val connection: StateFlow<RemoteConnection> = mutableConnection.asStateFlow()

    /** The controlled device as a player; idle and empty while [connection] is [RemoteConnection.Off]. */
    val player = RemotePlayer(scope, clockMs)

    private sealed interface Request {
        class Connect(val device: RemoteDevice, val stopPlayback: Boolean) : Request

        class Leave(val stopPlayback: Boolean) : Request
    }

    private val requests = Channel<Request>(Channel.UNLIMITED)

    init {
        scope.launch {
            var control: Job? = null
            var controlled: RemoteDevice? = null
            for (request in requests) {
                when (request) {
                    is Request.Connect -> {
                        if (request.stopPlayback) player.stopAndClear(STOP_ANSWER_WAIT_MS)
                        control?.cancelAndJoin()
                        player.clear()
                        controlled?.let { withdraw(it.id) }
                        controlled = request.device
                        control = launch { control(request.device) }
                    }
                    is Request.Leave -> {
                        if (request.stopPlayback) player.stopAndClear(STOP_ANSWER_WAIT_MS)
                        control?.cancelAndJoin()
                        control = null
                        player.clear()
                        mutableConnection.value = RemoteConnection.Off
                        controlled?.let { withdraw(it.id) }
                        controlled = null
                    }
                }
            }
        }
    }

    /** The account's other devices that let themselves be controlled, the offline ones too; empty while signed out. */
    suspend fun list(): List<RemoteDevice> {
        val token = sessionToken() ?: return emptyList()
        return authed(token) { api.devices(token) }
    }

    /**
     * Enters the mode on [device], leaving any other first: with [stopPlayback] that one is told to stop and to empty
     * its queue before its session closes, as [leave] does; otherwise it plays on by itself. [connection] goes from the
     * device left to [device] without passing [RemoteConnection.Off].
     */
    fun connect(device: RemoteDevice, stopPlayback: Boolean) {
        requests.trySend(Request.Connect(device, stopPlayback))
    }

    /**
     * Leaves the mode. With [stopPlayback] the device is first told to stop and to empty its queue; otherwise it plays
     * on by itself.
     */
    fun leave(stopPlayback: Boolean) {
        requests.trySend(Request.Leave(stopPlayback))
    }

    private suspend fun <T> authed(token: String, call: suspend () -> T): T = try {
        call()
    } catch (refusal: RemoteDevicesRefusal) {
        if (refusal.reason == RemoteDevicesRefusal.UNAUTHORIZED) sessionEnded(token)
        throw refusal
    }

    /** Tells the service this device no longer waits for [deviceId] on the relay; the device stops waiting too. */
    private suspend fun withdraw(deviceId: Long) {
        if (deviceId !in asked.getAndUpdate { it - deviceId }) return
        val token = sessionToken() ?: return
        try {
            withTimeoutOrNull(WITHDRAW_TIMEOUT_MS) { api.withdraw(token, deviceId) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            // The pair ends by itself a minute after both sides left it.
            log?.log(Logger.Level.WARN, "remote play: withdrawing the relay request failed", e)
        }
    }

    // ---- the controlling end ----

    /** Devices this session may have a live relay request for. */
    private val asked = MutableStateFlow<Set<Long>>(emptySet())

    /** [token] is the session a relay connection rides. */
    private class Opened(val session: ControllerSession, val relay: RelaySocket? = null, val pair: RelayPair? = null, val token: String? = null) {
        fun close() {
            session.close()
            relay?.close()
        }
    }

    /** A relay pair this device was on and when it lost it: the host may still be waiting there. */
    private class RelayPair(val relay: String, val pair: String, var lostAt: Long = 0L) {
        val budget = RelayBudget()
    }

    /** [failures] is the connect's, through all its tries. */
    private class Attempt(val failures: CaptureOnce) {
        val winner = CompletableDeferred<Opened?>()

        @Volatile
        var refused = false

        @Volatile
        var versionGap: RemoteVersionGap? = null

        @Volatile
        var deviceOff = false

        @Volatile
        var signedOut = false

        @Volatile
        var rateLimited = false

        @Volatile
        var code: String? = null

        @Volatile
        var taken: RemoteDeviceTakenException? = null
    }

    private suspend fun control(first: RemoteDevice) {
        val log = log?.fork("control", mapOf("device" to first.id))
        var device: RemoteDevice? = first
        var known = first
        var backoffMs = FIRST_RETRY_MS
        var rejoin: RelayPair? = null
        val failures = CaptureOnce()
        while (true) {
            var reason = RemoteLostReason.DeviceOff
            var code: String? = null
            val target = device
            val key = target?.key?.takeIf { target.online }
            val gap = target?.versionGap
            if (target != null && key != null && gap != null) {
                // Known from its record: no connection is opened to find it out.
                known = target
                reason = gap.lostReason()
                backoffMs = MAX_BACKOFF_MS
            } else if (target != null && key != null) {
                known = target
                mutableConnection.value = if (target.lan != null) RemoteConnection.ConnectingLan(target) else RemoteConnection.WaitingForDevice(target)
                val attempt = Attempt(failures)
                val opened = open(target, key, rejoin, attempt, log)
                rejoin = null
                if (opened != null) {
                    mutableConnection.value = when (opened.session.transport) {
                        RemoteTransport.Lan -> RemoteConnection.ConnectedLan(target)
                        RemoteTransport.Relay -> RemoteConnection.ConnectedRelay(target)
                    }
                    log?.info("remote play: controlling over ${opened.session.transport.name.lowercase()}")
                    var closed: RelayClosedException? = null
                    var taken: RemoteDeviceTakenException? = null
                    try {
                        coroutineScope {
                            // The local network won: the device need not come to the relay for this session.
                            if (opened.relay == null) launch { withdraw(target.id) }
                            opened.session.run(player)
                        }
                    } catch (e: RemoteDeviceTakenException) {
                        taken = e
                        val why = if (e.playingOn != null) {
                            "the device plays on another now"
                        } else {
                            "a newer connection of this device's id took the device over"
                        }
                        log?.log(Logger.Level.INFO, "remote play: $why", e)
                    } catch (e: IOException) {
                        closed = e as? RelayClosedException
                        log?.log(Logger.Level.WARN, "remote play: the connection to the device broke", e)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        failures.report(log, e, "remote play: the session with the device failed")
                    } finally {
                        opened.relay?.close()
                    }
                    if (taken != null) {
                        lostTo(target, taken)
                        return
                    }
                    if (closed?.unauthorized == true) {
                        opened.token?.let { sessionEnded(it) }
                        player.clear()
                        mutableConnection.value = RemoteConnection.Off
                        return
                    }
                    rejoin = opened.pair?.takeIf { closed?.pairGone != true }?.also { it.lostAt = clockMs() }
                    reason = RemoteLostReason.Dropped
                    backoffMs = if (closed?.rateLimited == true) 2 * RATE_LIMIT_WAIT_MS else FIRST_RETRY_MS
                } else {
                    if (attempt.signedOut) {
                        player.clear()
                        mutableConnection.value = RemoteConnection.Off
                        return
                    }
                    val taken = attempt.taken
                    if (taken != null) {
                        lostTo(target, taken)
                        return
                    }
                    val helloGap = attempt.versionGap
                    if (helloGap != null) backoffMs = MAX_BACKOFF_MS
                    reason = when {
                        helloGap != null -> helloGap.lostReason()
                        attempt.refused -> RemoteLostReason.Refused
                        attempt.deviceOff -> RemoteLostReason.DeviceOff
                        else -> RemoteLostReason.Unreachable
                    }
                    code = attempt.code
                    if (attempt.rateLimited) backoffMs = backoffMs.coerceAtLeast(2 * RATE_LIMIT_WAIT_MS)
                }
            }
            val wait = Random.nextLong(backoffMs / 2, backoffMs + 1)
            mutableConnection.value = RemoteConnection.Lost(known, reason, code, wait)
            delay(wait)
            backoffMs = (backoffMs * 2).coerceAtMost(MAX_BACKOFF_MS)
            // A restarted device has a new key, a moved one another address: every retry starts from its record.
            device = try {
                list().firstOrNull { it.id == known.id }
            } catch (e: CancellationException) {
                throw e
            } catch (refusal: RemoteDevicesRefusal) {
                if (refusal.reason == RemoteDevicesRefusal.UNAUTHORIZED) {
                    player.clear()
                    mutableConnection.value = RemoteConnection.Off
                    return
                }
                log?.log(Logger.Level.WARN, "remote play: listing the devices was refused", refusal)
                known
            } catch (e: Exception) {
                failures.report(log, e, "remote play: listing the devices failed")
                known
            }
        }
    }

    /** [device] turned this one away ([taken]): it is not tried again, and the device need not come to the relay. */
    private suspend fun lostTo(device: RemoteDevice, taken: RemoteDeviceTakenException) {
        withdraw(device.id)
        mutableConnection.value = RemoteConnection.Lost(device, RemoteLostReason.Taken, null, 0L, taken.controller, taken.playingOn)
    }

    /** Every local address and the relay at once; the first finished handshake wins and the rest are dropped. */
    private suspend fun open(device: RemoteDevice, key: ByteString, rejoin: RelayPair?, attempt: Attempt, log: Logger?): Opened? {
        // The winning relay socket outlives this call: its collector belongs to the control job.
        val relayScope = CoroutineScope(coroutineContext)
        try {
            return coroutineScope {
                val lan = device.lan?.let { lan -> lan.addresses.map { address -> launch { tryLan(key, address, lan.port, attempt, log) } } }.orEmpty()
                val relay = launch { tryRelay(relayScope, device, key, rejoin, attempt, log) }
                launch {
                    lan.joinAll()
                    if (lan.isNotEmpty() && relay.isActive && !attempt.winner.isCompleted) {
                        mutableConnection.value = RemoteConnection.WaitingForDevice(device)
                    }
                    relay.join()
                    attempt.winner.complete(null)
                }
                val opened = attempt.winner.await()
                coroutineContext.cancelChildren()
                opened
            }
        } catch (e: CancellationException) {
            // A try may have won and handed its connection over just as this was cancelled: nobody else closes it.
            attempt.winner.complete(null)
            withContext(NonCancellable) { attempt.winner.await() }?.close()
            throw e
        }
    }

    private suspend fun tryLan(key: ByteString, address: String, port: Int, attempt: Attempt, log: Logger?) {
        var pipe: BytePipe? = null
        try {
            val handshake = withTimeoutOrNull(LAN_TIMEOUT_MS) {
                val connected = connectLan(address, port, LAN_TIMEOUT_MS.toInt()).also { pipe = it }
                ControllerSession.handshake(connected, key, controllerName(), controllerId())
            }
            val session = handshake?.let {
                withTimeoutOrNull(ControllerSession.FIRST_STATE_TIMEOUT_MS) { it.firstState(RemoteTransport.Lan, log, clockMs) }
            }
            if (session != null && attempt.winner.complete(Opened(session))) pipe = null
        } catch (e: RemotePlayProtocolException) {
            attempt.refuse(e, log)
        } catch (e: RemoteDeviceTakenException) {
            attempt.taken(e, log)
        } catch (e: IOException) {
            log?.debug { "remote play: no local route: ${e.message}" }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            attempt.failures.report(log, e, "remote play: opening a local session failed")
        } finally {
            pipe?.close()
        }
    }

    private suspend fun tryRelay(scope: CoroutineScope, device: RemoteDevice, key: ByteString, rejoin: RelayPair?, attempt: Attempt, log: Logger?) {
        val token = sessionToken() ?: run {
            attempt.signedOut = true
            return
        }
        asked.update { it + device.id }
        if (rejoin != null && clockMs() - rejoin.lostAt < REJOIN_WINDOW_MS) {
            if (tryPair(scope, token, key, rejoin, REJOIN_PEER_WAIT_MS, attempt, log)) return
            if (attempt.signedOut || attempt.rateLimited) return
        }
        val ticket = try {
            authed(token) { api.connect(token, device.id) }
        } catch (e: CancellationException) {
            throw e
        } catch (refusal: RemoteDevicesRefusal) {
            if (refusal.reason == RemoteDevicesRefusal.UNAUTHORIZED) attempt.signedOut = true
            attempt.code = refusal.code
            log?.log(Logger.Level.WARN, "remote play: asking for a relay pair was refused", refusal)
            return
        } catch (e: Exception) {
            attempt.code = e.errorCode()
            attempt.failures.report(log, e, "remote play: asking for a relay pair failed")
            return
        }
        if (ticket == null) {
            attempt.deviceOff = true
            return
        }
        tryPair(scope, token, key, RelayPair(ticket.relay, ticket.pair), RELAY_PEER_WAIT_MS, attempt, log)
    }

    /** Joins [pair] and waits up to [peerWaitMs] for the device there; true when this connection won. */
    private suspend fun tryPair(
        scope: CoroutineScope,
        token: String,
        key: ByteString,
        pair: RelayPair,
        peerWaitMs: Long,
        attempt: Attempt,
        log: Logger?,
    ): Boolean {
        val relay = RelaySocket(scope, api.relay(token, pair.relay, pair.pair), log, pair.budget)
        var won = false
        try {
            val stay = withTimeoutOrNull(peerWaitMs) { relay.nextStay() } ?: return false
            val handshake = withTimeoutOrNull(RELAY_HANDSHAKE_TIMEOUT_MS) {
                ControllerSession.handshake(stay, key, controllerName(), controllerId())
            }
            val session = handshake?.let {
                withTimeoutOrNull(ControllerSession.FIRST_STATE_TIMEOUT_MS) { it.firstState(RemoteTransport.Relay, log, clockMs) }
            }
            won = session != null && attempt.winner.complete(Opened(session, relay, pair, token))
        } catch (e: RemotePlayProtocolException) {
            attempt.refuse(e, log)
        } catch (e: RemoteDeviceTakenException) {
            attempt.taken(e, log)
        } catch (e: RelayClosedException) {
            if (e.unauthorized) {
                attempt.signedOut = true
                sessionEnded(token)
            }
            if (e.rateLimited) attempt.rateLimited = true
            log?.log(Logger.Level.WARN, "remote play: the relay closed the pair", e)
        } catch (e: IOException) {
            log?.log(Logger.Level.WARN, "remote play: the relay socket failed", e)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            attempt.failures.report(log, e, "remote play: opening a relay session failed")
        } finally {
            if (!won) relay.close()
        }
        return won
    }

    /** The host turned this device away: every way to it says the same, so the attempt ends here. */
    private fun Attempt.taken(failure: RemoteDeviceTakenException, log: Logger?) {
        taken = failure
        log?.log(Logger.Level.INFO, "remote play: the device turned this one away", failure)
        winner.complete(null)
    }

    private fun Attempt.refuse(failure: RemotePlayProtocolException, log: Logger?) {
        if (failure is RemoteVersionException) {
            versionGap = failure.gap
            log?.log(Logger.Level.WARN, "remote play: no wire version in common with the device", failure)
            return
        }
        refused = true
        code = HANDSHAKE_FAILURE_CODE
        val coded = TechnicalException(HANDSHAKE_FAILURE_CODE, "remote play handshake failed", cause = failure)
        log?.log(Logger.Level.WARN, "remote play: the device's handshake failed", coded)
    }

    // ---- the playing end ----

    /** The session this run published this device under. */
    @Volatile
    private var publishedAs: String? = null

    /**
     * Publishes this device as [identity] and serves its controllers through [host] until cancelled or the account's
     * session ends; then stops listening. Its record stays, and the account lists the device as offline once it is
     * 90 s old, until [unpublish]. Returns at once while signed out.
     */
    suspend fun publish(host: RemoteHost, identity: () -> RemoteDeviceIdentity) {
        val token = sessionToken() ?: return
        publishedAs = token
        // New at every sign-in too: whoever knew this device through another account must not reach it with the old key.
        val recordKey = secureRandomBytes(SecureChannel.KEY_BYTES).toByteString()
        val log = log?.fork("publish")
        val listener = try {
            withContext(Dispatchers.IO) { openLanListener() }
        } catch (e: IOException) {
            log?.log(Logger.Level.WARN, "remote play: no local port to listen on, relay only", e)
            null
        }
        try {
            coroutineScope {
                listener?.let { launch { acceptLan(it, host, recordKey, log) } }
                // One socket per pair: an asked pair stays listed until this device is on it.
                val joined = HashMap<String, Job>()
                val failures = CaptureOnce()
                // A restarted service has lost this device's record and its controllers' pairs: the record goes
                // back at once and the polls come quicker for a while, for the controllers that ask again.
                val restarted = Channel<Unit>(Channel.CONFLATED)
                var quickUntil = 0L
                while (true) {
                    val poll = try {
                        val addresses = if (listener == null) emptyList() else withContext(Dispatchers.IO) { lanAddresses() }
                        val lan = listener?.takeIf { addresses.isNotEmpty() }?.let { LanEndpoint(addresses, it.port) }
                        val device = identity()
                        api.publish(token, DeviceRecord(remoteDeviceName(device.name, fallback = device.kind), device.kind, recordKey, lan))
                    } catch (e: CancellationException) {
                        throw e
                    } catch (refusal: RemoteDevicesRefusal) {
                        log?.log(Logger.Level.WARN, "remote play: publishing this device was refused", refusal)
                        if (refusal.reason == RemoteDevicesRefusal.UNAUTHORIZED) {
                            sessionEnded(token)
                            coroutineContext.cancelChildren()
                            return@coroutineScope
                        }
                        null
                    } catch (e: Exception) {
                        failures.report(log, e, "remote play: publishing this device failed")
                        null
                    }
                    joined.values.removeAll { !it.isActive }
                    for (want in poll?.want.orEmpty()) {
                        if (want.pair in joined || joined.size >= MAX_RELAY_PAIRS) continue
                        joined[want.pair] = launch { serveRelay(host, recordKey, token, want, restarted, log) }
                    }
                    val pollMs = poll?.pollMs?.coerceIn(MIN_POLL_MS, MAX_POLL_MS) ?: DEFAULT_POLL_MS
                    val waitMs = if (clockMs() < quickUntil) minOf(pollMs, RESTART_POLL_MS) else pollMs
                    if (withTimeoutOrNull(waitMs) { restarted.receive() } != null) {
                        quickUntil = clockMs() + RESTART_QUICK_MS
                        delay(RESTART_POLL_MS)
                    }
                }
            }
        } finally {
            listener?.close()
        }
    }

    /**
     * This device stops being one (signed out, or no longer allowing control): its record is withdrawn and the account
     * lists it no more. Not for an app that merely closes: that one stays listed, offline. Nothing when this run never
     * published.
     */
    suspend fun unpublish() {
        val token = publishedAs ?: return
        publishedAs = null
        try {
            api.unpublish(token)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log?.log(Logger.Level.WARN, "remote play: withdrawing this device's record failed", e)
        }
    }

    private suspend fun acceptLan(listener: LanListener, host: RemoteHost, recordKey: ByteString, log: Logger?) = coroutineScope {
        val strangers = Semaphore(MAX_UNAUTHENTICATED)
        var count = 0
        while (true) {
            val pipe = try {
                listener.accept()
            } catch (e: LanConnectionException) {
                log?.log(Logger.Level.WARN, "remote play: a local connection failed before its handshake", e)
                continue
            } catch (e: IOException) {
                log?.log(Logger.Level.WARN, "remote play: the local listener stopped", e)
                break
            }
            if (!strangers.tryAcquire()) {
                pipe.close()
                continue
            }
            val connectionLog = log?.fork("controller", mapOf("transport" to "lan", "connection" to ++count))
            launch {
                var authenticated = false
                try {
                    host.serve(pipe, recordKey, RemoteTransport.Lan, connectionLog) {
                        authenticated = true
                        strangers.release()
                    }
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    connectionLog?.captureUnlessEnvironmental(e, "remote play: serving a controller failed")
                } finally {
                    if (!authenticated) strangers.release()
                }
            }
        }
    }

    /** Joins the relay pair a phone asked for and serves it there, through its rejoins, until it stays away. */
    private suspend fun serveRelay(
        host: RemoteHost,
        recordKey: ByteString,
        token: String,
        want: PairRequest,
        restarted: Channel<Unit>,
        log: Logger?,
    ) = coroutineScope {
        val connectionLog = log?.fork("controller", mapOf("transport" to "relay", "from" to (want.from ?: -1L)))
        var failures = 0
        var strangers = 0
        val budget = RelayBudget()
        while (true) {
            val relay = RelaySocket(this, api.relay(token, RELAY_PATH, want.pair), connectionLog, budget)
            try {
                // A socket that broke under a session fails the next wait and is opened again below.
                while (true) {
                    val stay = withTimeoutOrNull(REJOIN_WINDOW_MS) { relay.nextStay() } ?: return@coroutineScope
                    failures = 0
                    // A stay may end before its handshake (the phone's socket was replaced, it came with an old key
                    // and comes again with the new one): this device stays on the pair for the next, a few times.
                    if (host.serve(stay, recordKey, RemoteTransport.Relay, connectionLog)) {
                        strangers = 0
                    } else if (++strangers >= RELAY_RETRIES) {
                        return@coroutineScope
                    }
                    // Ended from this end with the peer still on the pair: only this socket's close tells it.
                    if (!stay.left) break
                }
            } catch (e: RelayClosedException) {
                if (e.unauthorized) sessionEnded(token)
                if (e.restarted) restarted.trySend(Unit)
                connectionLog?.log(Logger.Level.INFO, "remote play: the relay closed the pair", e)
                return@coroutineScope
            } catch (e: IOException) {
                connectionLog?.log(Logger.Level.WARN, "remote play: the relay socket failed", e)
                if (++failures > RELAY_RETRIES) return@coroutineScope
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                connectionLog?.captureUnlessEnvironmental(e, "remote play: serving a controller failed")
                return@coroutineScope
            } finally {
                relay.close()
            }
            delay(RELAY_RETRY_MS * failures)
        }
    }

    companion object {
        /** A local address gets this long to connect and finish its handshake, up to the `hi`. */
        const val LAN_TIMEOUT_MS = 1_500L

        /** The device's poll, plus slack: how long a new pair waits for it on the relay. */
        const val RELAY_PEER_WAIT_MS = 40_000L

        /** How long either side may be gone from a pair and still come back to it. */
        const val REJOIN_WINDOW_MS = 60_000L
        private const val REJOIN_PEER_WAIT_MS = 5_000L
        private const val RELAY_HANDSHAKE_TIMEOUT_MS = 10_000L
        private const val FIRST_RETRY_MS = 500L
        private const val MAX_BACKOFF_MS = 30_000L
        private const val STOP_ANSWER_WAIT_MS = 2_000L
        private const val WITHDRAW_TIMEOUT_MS = 3_000L

        /** The relay counts frames and bytes over 10 s; a socket it closed for them stays away at least that long. */
        private const val RATE_LIMIT_WAIT_MS = 10_000L

        private const val DEFAULT_POLL_MS = 30_000L
        private const val MIN_POLL_MS = 5_000L
        private const val MAX_POLL_MS = 10 * 60_000L

        /** After the service restarted under a controller: the poll for the next [RESTART_QUICK_MS]. */
        private const val RESTART_POLL_MS = 5_000L
        private const val RESTART_QUICK_MS = 60_000L
        private const val RELAY_PATH = "v1/account/relay"
        private const val RELAY_RETRIES = 3
        private const val RELAY_RETRY_MS = 1_000L

        /** The service keeps at most 8 live pairs per device. */
        private const val MAX_RELAY_PAIRS = 8

        /** Strangers on the local network that may hold a connection before proving the key. */
        private const val MAX_UNAUTHENTICATED = 4

        private const val HANDSHAKE_FAILURE_CODE = "E95006"
    }
}
