package io.ymusic.ymix

/** A video as a station's order lists it. */
data class YmixTrack(val videoId: String, val title: String, val channel: String, val durationMs: Long)

/** Whoever made a station, by nickname (another account's username never leaves the service); [badge] as in [YmixMe]. */
data class YmixStationCreator(val userId: Long?, val nickname: String, val badge: YmixBadge?)

/**
 * A playlist its creator made, played in a fixed looping order to everyone who joins, in sync, while [onAir]. [id] is
 * also its live room id and chat room id. [ver] goes up on every write to it but [listeners] and [now], which the live
 * channel sends on their own: of two copies, the higher is newer.
 */
data class YmixStation(
    /** `s` + a decimal number. */
    val id: String,
    val title: String,
    /** ISO 3166-1 alpha-2; null for none. */
    val country: String?,
    val creator: YmixStationCreator,
    /** Listed and playing; off air, the running play finishes and nothing follows. */
    val onAir: Boolean,
    /** People in it now. */
    val listeners: Int,
    /** People who ever stayed in it 30 s. */
    val listened: Int,
    /** Accounts that like it now. */
    val likes: Int,
    val now: YmixPlay?,
    val ver: Long,
) {
    companion object {
        /** Whether a live room id names a station (`s42`) rather than a room (`global`, a country). */
        fun isStationId(roomId: String): Boolean = roomId.length > 1 && roomId[0] == 's' && (1 until roomId.length).all { roomId[it] in '0'..'9' }
    }
}

/** The station list's orders, [wire] the service's `sort`. */
enum class YmixStationSort(val wire: String) {
    /** Featured stations, then the most listened-to now, then the newest; a later page may repeat a station. */
    RECOMMENDED("recommended"),
    LISTENING("listening"),
    POPULAR("popular"),
    LIKED("liked"),
    NEWEST("newest"),
}

/** Why a station is off air; [OTHER] is a reason this build doesn't know. */
enum class YmixStationOffReason(val wire: String) {
    /** It never went live. */
    NEW("new"),

    /** Its creator stopped it. */
    STOPPED("stopped"),

    /** ymix took it off; it can't go live until ymix puts it back. */
    ADMIN("admin"),

    /** No video of it could play. */
    UNPLAYABLE("unplayable"),

    /** Nobody listened to it for 30 days; going live again brings it back. */
    IDLE("idle"),
    OTHER(""),
    ;

    companion object {
        fun of(wire: String?): YmixStationOffReason? = wire?.let { reason -> entries.firstOrNull { it.wire == reason } ?: OTHER }
    }
}

/**
 * The creator's view of their own [station]: [videoCount] videos in its playlist, why it is off air ([offReason], null
 * on air), and the bought tickets going live would take now ([liveCost]: 1 while another of the account's stations is
 * on air, for a station that hasn't paid before; else 0. It changes as the others go on and off air).
 */
data class YmixMyStation(val station: YmixStation, val videoCount: Int, val offReason: YmixStationOffReason?, val liveCost: Int)

/** Every station of the account, on air first, and what going live would take for one not yet created ([liveCost]). */
data class YmixMyStations(val stations: List<YmixMyStation>, val liveCost: Int)

/** What the creator's app read about a video from YouTube, sent as an unverified claim; [live] a running or upcoming broadcast. */
data class YmixVideoClaim(val videoId: String, val title: String, val channel: String, val durationMs: Long, val live: Boolean)

/** A row of the creator's playlist: [state] from the check when it last came up to play, and the countries it can't play in. */
data class YmixStationVideo(val track: YmixTrack, val state: State, val blockedIn: List<String>) {
    enum class State(val wire: String) {
        /** Not checked yet (or the check couldn't answer): it plays on the creator's claim. */
        UNKNOWN("unknown"),
        OK("ok"),

        /** It can't play anywhere: skipped. */
        UNAVAILABLE("unavailable"),

        /** The check found it isn't music: skipped like [UNAVAILABLE]. */
        NOT_MUSIC("not_music"),
        ;

        /** It counts toward the videos a station needs on air. */
        val playable: Boolean get() = this != UNAVAILABLE && this != NOT_MUSIC
    }
}

/**
 * A station's whole playlist in order, as its creator edits it. [pver] goes up on every change to it (a video's state
 * included), and a reorder must name the one it was made on.
 */
data class YmixStationPlaylist(val pver: Long, val videos: List<YmixStationVideo>)

/** A creator's change to a station: a [title] left null stays; [country] sets it, [clearCountry] takes it off. */
data class YmixStationEdit(val title: String? = null, val country: String? = null, val clearCountry: Boolean = false)

/** A station's [title] and its playlist in order, without the videos it skips (unavailable, not music). */
data class YmixStationVideos(val title: String, val videos: List<YmixTrack>)

/** A station and whether the signed-in account likes it (false signed out). */
data class YmixStationDetail(val station: YmixStation, val liked: Boolean)

/** A station's likes after a like or unlike, and the account's own. */
data class YmixStationLike(val likes: Int, val liked: Boolean)

/** A station gone live: the creator's view of it, and the account after the ticket it took, if any. */
data class YmixStationLive(val station: YmixMyStation, val me: YmixMe)

/** A country with [onAir] stations on air. */
data class YmixStationCountry(val country: String, val onAir: Int)

/** The station list's countries, most stations first, and the caller's own ([yours], null when unknown). */
data class YmixStationCountries(val yours: String?, val countries: List<YmixStationCountry>) {
    /** The country the list opens on: [yours] when it has stations; null for all countries. */
    val opensOn: String? get() = yours?.takeIf { country -> countries.any { it.country == country } }
}

/** Search results: stations by title or creator, and stations holding a song by that title ([withSong]). */
data class YmixStationSearch(val stations: List<YmixStation>, val withSong: List<YmixStation>) {
    /** Every station found, once: those by title or creator first, then those holding a song. */
    val all: List<YmixStation> = (stations + withSong).distinctBy { it.id }
}

/** A [station] whose playlist holds songs a search matched: [videoIds], the soonest to start there first. */
data class YmixStationSongs(val station: YmixStation, val videoIds: List<String>)

/** The joined station's playlist in its own order, without the videos it skips; [pver] goes up as it changes. */
data class YmixPlaylist(val pver: Long, val items: List<YmixTrack>)
