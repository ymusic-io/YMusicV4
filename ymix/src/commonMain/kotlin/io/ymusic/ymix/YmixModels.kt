package io.ymusic.ymix

/**
 * A track that has played, plays now, or plays next. [score] is the votes it won with; null for a fallback pick.
 * [durationMs] is the whole media; the room plays it without its first [skipStartMs] and last [skipEndMs] (a non-music
 * intro or outro), so it lasts [playableMs] from [startsAt] to [endsAt].
 */
data class YmixPlay(
    val videoId: String,
    val title: String,
    val channel: String,
    val durationMs: Long,
    val seq: Long,
    /** Server clock, epoch ms. */
    val startsAt: Long,
    val score: Int?,
    val skipStartMs: Long = 0,
    val skipEndMs: Long = 0,
) {
    val playableMs: Long get() = (durationMs - skipStartMs - skipEndMs).coerceAtLeast(0)

    /** Where the room's play of the media ends: the skipped outro's start. */
    val mediaEndMs: Long get() = durationMs - skipEndMs

    /** Server clock, epoch ms. */
    val endsAt: Long get() = startsAt + playableMs
}

/**
 * A video in the running for the next play, in the chart's order: [score] down, then [at] (the last vote) down, then
 * [videoId]. [ver] goes up on every write to it; a copy with a lower one is older.
 */
data class YmixCandidate(
    val videoId: String,
    val title: String,
    val channel: String,
    val durationMs: Long,
    val score: Int,
    val at: Long,
    val ver: Long,
)

/** The chart's order, the same on the service and every client. */
val YmixChartOrder: Comparator<YmixCandidate> = Comparator { a, b ->
    when {
        a.score != b.score -> b.score.compareTo(a.score)
        a.at != b.at -> b.at.compareTo(a.at)
        else -> a.videoId.compareTo(b.videoId)
    }
}

/**
 * A song the room follows outside the chart for this client (`watch`): its numbers, [score] 0 when it has no votes.
 * [cooldownUntil] is null while it can be voted for (server clock). [known] false: the service lacks fresh metadata for
 * it, so a vote carries a claim.
 */
data class YmixWatched(val score: Int, val ver: Long, val cooldownUntil: Long?, val known: Boolean = true)

/**
 * A donor badge, [wire] its service name. What each takes is the service's own and never reaches the app; a name this
 * build doesn't know reads as none.
 */
enum class YmixBadge(val wire: String) {
    SILVER("silver"),
    GOLD("gold"),
    PLATINUM("platinum"),
    DIAMOND("diamond"),
    CROWN("crown"),
    ;

    companion object {
        fun of(wire: String?): YmixBadge? = entries.firstOrNull { it.wire == wire }
    }
}

/** The signed-in account, as a room or a call answered it. */
data class YmixMe(
    /** Up one on every write to the account; of two copies, the higher is newer. */
    val ver: Long,
    /** The account's own nickname; null when the service didn't send it. */
    val nickname: String?,
    /** When the free ticket is (or was) ready, server clock. */
    val freeTicketAt: Long,
    val paidTickets: Int,
    /** The account made a purchase (tickets or a coffee). */
    val premium: Boolean,
    val badge: YmixBadge?,
    /** The room is allowed from the caller's country and the account isn't vote-banned. */
    val canVote: Boolean,
    /** Premium and not muted. */
    val canChat: Boolean,
    /** A refund left the account owing tickets: the service refuses its votes, and the app offers no purchases. */
    val purchaseBlocked: Boolean = false,
) {
    fun freeTicketReady(serverNow: Long): Boolean = freeTicketAt <= serverNow

    /** What the account can vote with now: the bought tickets, plus the free one once it is ready. */
    fun tickets(serverNow: Long): Int = paidTickets.coerceAtLeast(0) + if (freeTicketReady(serverNow)) 1 else 0
}

/**
 * The signed-in account's tickets per song in the watched room's current rounds, newest vote first, at most [MAX]
 * songs: `me.votes.init` sets them, `me.votes.append` puts a song's new total in front, and a song leaves when its round
 * ends. A song not in it holds none.
 */
data class YmixMyVotes(val songs: List<YmixSongTickets> = emptyList()) {
    fun ticketsOn(videoId: String): Int = songs.firstOrNull { it.videoId == videoId }?.tickets ?: 0

    /** [videoId] at [tickets] in front; 0 or less takes it out. */
    fun with(videoId: String, tickets: Int): YmixMyVotes {
        val rest = songs.filterNot { it.videoId == videoId }
        return YmixMyVotes(if (tickets > 0) (listOf(YmixSongTickets(videoId, tickets)) + rest).take(MAX) else rest)
    }

    fun without(videoIds: Collection<String>): YmixMyVotes =
        if (songs.none { it.videoId in videoIds }) this else YmixMyVotes(songs.filterNot { it.videoId in videoIds })

    companion object {
        /** The service sends the newest 100; a song beyond them reads as not voted. */
        const val MAX = 100
    }
}

data class YmixSongTickets(val videoId: String, val tickets: Int)

data class YmixChatMessage(
    val id: Long,
    /** The author's account id (what [YmixApi.block] takes); null when the service didn't send it. */
    val userId: Long?,
    /** The author's nickname; another account's username never leaves the service. */
    val nickname: String,
    /** The author's. */
    val badge: YmixBadge?,
    val text: String,
    val at: Long,
)

/**
 * A room's rules, from its `state`; [fallback] stands in before the first one. [regions] are the countries a song must
 * play in for this room; a spent free ticket comes back [freeTicketMs] after the spend.
 */
data class YmixRules(
    val minDurationMs: Long,
    val maxDurationMs: Long,
    val lockInMs: Long,
    val regions: List<String>,
    val freeTicketMs: Long = DEFAULT_FREE_TICKET_MS,
) {
    /** A search result whose length the room takes; one without a length (live) doesn't fit. */
    fun fits(durationMs: Long?): Boolean = durationMs != null && durationMs in minDurationMs..maxDurationMs

    companion object {
        /** The service's default, for a server that doesn't send `freeTicketS`. */
        const val DEFAULT_FREE_TICKET_MS = 600_000L

        private val GLOBAL = YmixRules(120_000, 600_000, 20_000, listOf("ID", "IN", "BR", "MX", "US"))

        /** The service's defaults for [roomId]: Global needs its top audience countries, a country room its own. */
        fun fallback(roomId: String?): YmixRules = if (roomId == null || roomId == GLOBAL_ROOM) GLOBAL else GLOBAL.copy(regions = listOf(roomId))
    }
}

/** A room as the room list shows it. */
data class YmixRoomInfo(
    /** `global` or an ISO country code in upper case. */
    val id: String,
    val listeners: Int,
    val now: YmixPlay?,
    /** Votes from the caller's country are allowed here. */
    val canVote: Boolean,
)

/** The room list, and where the live channel is served (the leaf pool); null = the API host's `/v1/ymix/live`. */
/** [enabled] false: the service has ymix switched off, and [rooms] is empty. */
data class YmixRoomList(val rooms: List<YmixRoomInfo>, val liveUrl: String?, val enabled: Boolean = true)

/** A short-lived pass for the live channel's upgrade (`Authorization: Ticket …`); [expiresAt] is server clock. */
data class YmixLiveTicket(val ticket: String, val expiresAt: Long)

enum class YmixProductKind(val wire: String) { CONSUMABLE("consumable"), SUBSCRIPTION("subscription") }

/** What a product is for: a ticket bundle, or a coffee (one-time or monthly) that gives tickets back. */
enum class YmixProductGroup(val wire: String) { TICKETS("tickets"), COFFEE("coffee") }

/**
 * A store product; its id is the Google Play product id. [tickets] is what one purchase (or a subscription's renewal)
 * grants, [valueCents] its catalog value in USD cents.
 */
data class YmixProduct(val id: String, val kind: YmixProductKind, val group: YmixProductGroup, val tickets: Int, val valueCents: Int)

/**
 * A verified purchase: the account after it and the tickets it [granted]; [premiumAwarded] when it made the account
 * Premium, [badgeAwarded] the badge it newly reached.
 */
class YmixPurchaseResult(val me: YmixMe, val granted: Int, val premiumAwarded: Boolean, val badgeAwarded: YmixBadge?)

const val GLOBAL_ROOM = "global"

/** One page of an account's history, newest first; [next] asks for the page after it, null at the end. */
class YmixPage<T>(val items: List<T>, val next: String?)

/**
 * A ticket coming or going ([at], server clock). [Kind.VOTE]: one run of taps on [videoId] in [roomId] (the service groups
 * taps a minute apart at most), [tickets] its total and [at] its last tap; [paid] false when the free ticket alone paid
 * for it. [Kind.PURCHASE]: [delta] tickets bought. [Kind.REFUND]: -tickets when Google refunded a purchase.
 * [Kind.ADMIN]: tickets given or taken by ymix.
 */
data class YmixTicketEntry(
    val kind: Kind,
    val at: Long,
    val delta: Int?,
    val roomId: String?,
    val videoId: String?,
    val title: String?,
    val channel: String?,
    val paid: Boolean,
    val tickets: Int,
) {
    enum class Kind(val wire: String) { VOTE("vote"), PURCHASE("purchase"), REFUND("refund"), ADMIN("admin") }
}

/** A Google Play purchase: a ticket bundle or a coffee, one-time or monthly (renewing until [expiresAt]), bought [at]. */
data class YmixPurchaseEntry(
    val productId: String,
    val kind: YmixProductKind,
    val group: YmixProductGroup,
    val tickets: Int?,
    val orderId: String?,
    val state: State,
    val expiresAt: Long?,
    val at: Long,
) {
    enum class State(val wire: String) { CREDITED("credited"), ACTIVE("active"), EXPIRED("expired"), REFUNDED("refunded") }
}
