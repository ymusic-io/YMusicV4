package io.ymusic.ymix

/** What the app read about a song from YouTube; a vote sends it as an unverified claim. */
data class YmixVideoMeta(
    val title: String,
    val channel: String,
    val channelId: String,
    val durationMs: Long,
    /** YouTube's category name, e.g. "Music". */
    val category: String,
    val familySafe: Boolean,
    val live: Boolean,
    /** ISO country codes the video plays in; null = everywhere. */
    val countries: List<String>?,
    /** YouTube asks a sign-in to confirm age. Checked here, not part of the claim. */
    val ageGated: Boolean,
    /** YouTube has no such video (removed, private, unknown); no other field holds. Checked here, not part of the claim. */
    val notFound: Boolean,
)

/**
 * The service's candidate filter (room-protocol.md § Vote metadata claims), run on the claim before a
 * vote goes out, with the reasons the service answers. The service still has the last word.
 */
object YmixFilter {
    const val MUSIC_CATEGORY = "Music"

    /** Why a room with [rules] refuses [meta] (`not_found`, `live`, `not_music`, `age`, `too_short`, `too_long`, `region`), or null. */
    fun reason(meta: YmixVideoMeta, rules: YmixRules): String? = when {
        meta.notFound -> "not_found"
        meta.live -> "live"
        meta.category != MUSIC_CATEGORY -> "not_music"
        meta.ageGated || !meta.familySafe -> "age"
        meta.durationMs < rules.minDurationMs -> "too_short"
        meta.durationMs > rules.maxDurationMs -> "too_long"
        meta.countries != null && !meta.countries.containsAll(rules.regions) -> "region"
        else -> null
    }
}
