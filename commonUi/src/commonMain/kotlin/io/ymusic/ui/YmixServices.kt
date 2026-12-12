package io.ymusic.ui

import io.ymusic.player.Player
import io.ymusic.settings.SettingsStore
import io.ymusic.ymix.YmixApi
import io.ymusic.ymix.YmixRoom
import io.ymusic.ymix.YmixStore
import io.ymusic.ymusicaccount.YmusicAccountApi
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.job
import kotlinx.coroutines.launch
import projectcommon.log.captureUnlessEnvironmental

/** The ymix service's clients at one base url, over the shell's HTTP stack. */
class YmixClients(val accounts: YmusicAccountApi, val ymix: YmixApi)

/**
 * ymix at one service [url]: the ymusic account, the watched room, the store and what rides them. One at a time per
 * process ([AppGraph.ymix]); [close] ends live mode and every job of them, the room's socket included, once the url
 * changes or goes. The account's session is kept in the settings, so the next instance starts signed in.
 */
class YmixServices internal constructor(
    val url: String,
    clients: YmixClients,
    leaves: StateFlow<List<String>>,
    player: Player,
    settings: SettingsStore,
    storeBilling: StoreBilling?,
    parent: CoroutineScope,
    logger: Logger?,
) {
    /** A main one: [live] calls the player. */
    private val scope = CoroutineScope(parent.coroutineContext + SupervisorJob(parent.coroutineContext.job))

    /** The ymusic account (ymix voting). */
    val accounts = YmusicAccounts(clients.accounts, settings, scope, logger)

    /** The watched ymix room. */
    val room = YmixRoom(clients.ymix, accounts, settings, scope, logger, leaves)

    /** The ymix store's service half. */
    val store = YmixStore(clients.ymix, accounts, room)

    /** Play purchases handed to the service; null without [StoreBilling]. */
    val purchases: YmixPurchases? = storeBilling?.let { billing ->
        YmixPurchases(billing, store, accounts, settings, scope, logger, badgeNow = { room.me.value?.badge })
    }

    /** "Claim Premium" for an owner of the Support Development app; null without [StoreBilling]. */
    val supporterClaim: SupporterClaim? = storeBilling?.let { billing -> SupporterClaim(billing, store, settings, scope, logger) }

    /** The player's live mode for [room]. */
    val live = YmixLive(player, room, scope, logger)

    /** The votes cast on [room], shared by every place that shows its ranking. */
    internal val votes: YmixVotes by lazy { YmixVotes(room, scope) }

    init {
        scope.launch {
            try {
                room.checkEnabled()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                logger?.fork("ymix")?.captureUnlessEnvironmental(e, "ymix: checking whether the service is on failed")
            }
        }
    }

    /** Main thread. */
    internal fun close() {
        live.stop()
        scope.cancel()
    }
}
