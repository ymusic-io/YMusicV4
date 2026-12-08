package io.ymusic.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.ymix_chat_premium_title
import io.ymusic.ui.resources.ymix_error_age
import io.ymusic.ui.resources.ymix_error_blocked
import io.ymusic.ui.resources.ymix_error_chat_empty
import io.ymusic.ui.resources.ymix_error_chat_too_long
import io.ymusic.ui.resources.ymix_error_cooldown
import io.ymusic.ui.resources.ymix_error_cooldown_generic
import io.ymusic.ui.resources.ymix_error_live
import io.ymusic.ui.resources.ymix_error_locked
import io.ymusic.ui.resources.ymix_error_muted
import io.ymusic.ui.resources.ymix_error_no_ticket
import io.ymusic.ui.resources.ymix_error_not_found
import io.ymusic.ui.resources.ymix_error_not_music
import io.ymusic.ui.resources.ymix_error_refund_blocked
import io.ymusic.ui.resources.ymix_error_region
import io.ymusic.ui.resources.ymix_error_room_not_allowed
import io.ymusic.ui.resources.ymix_error_signed_out
import io.ymusic.ui.resources.ymix_error_too_fast
import io.ymusic.ui.resources.ymix_error_too_long
import io.ymusic.ui.resources.ymix_error_too_many
import io.ymusic.ui.resources.ymix_error_too_short
import io.ymusic.ui.resources.ymix_error_unavailable
import io.ymusic.ui.resources.ymix_error_unknown_message
import io.ymusic.ui.resources.ymix_error_unknown_room
import io.ymusic.ui.resources.ymix_error_vote_banned
import io.ymusic.ui.resources.ymix_global
import io.ymusic.ymix.GLOBAL_ROOM
import io.ymusic.ymix.YmixRefusal
import kotlinx.coroutines.delay
import org.jetbrains.compose.resources.StringResource
import org.jetbrains.compose.resources.stringResource
import projectcommon.error.errorCode

/** The ymix screen follows the app's accent; only the ymix mark keeps the brand green ([YmixBrandGreen]). */
internal val YmixAccent: Color @Composable get() = DesignColors.Accent
internal val OnYmixAccent: Color @Composable get() = DesignColors.OnAccent
internal val YmixAccentSoft: Color @Composable get() = lerp(DesignColors.Surface, DesignColors.Accent, if (DesignColors.isDark) 0.22f else 0.08f)
internal val WarnInk: Color @Composable get() = if (DesignColors.isDark) Color(0xFFF6C9A6) else Color(0xFF6B2F0A)
internal val WarnSoft: Color @Composable get() = if (DesignColors.isDark) Color(0xFF3D261A) else Color(0xFFFCEBDD)

/** The server clock for what shows time: [now] steps every [CLOCK_TICK_MS] while [run] runs. Read only where time is drawn. */
@Stable
internal class YmixClock(private val serverNow: () -> Long) {
    var now by mutableLongStateOf(serverNow())
        private set

    suspend fun run(): Nothing {
        while (true) {
            now = serverNow()
            delay(CLOCK_TICK_MS)
        }
    }
}

@Composable
internal fun roomName(roomId: String?): String = when (roomId) {
    null, GLOBAL_ROOM -> stringResource(Res.string.ymix_global)
    else -> countryDisplayName(roomId)
}

/**
 * A failure for the user: a refusal as its own sentence, otherwise network / "Something went wrong (E…)". With
 * [serverNow], a cooldown refusal says when votes open.
 */
internal fun ymixErrorText(error: Throwable, chat: Boolean = false, serverNow: Long? = null): UiText {
    val code = error.errorCode() ?: "E94007"
    val reason = code.takeIf { it.startsWith(YmixRefusal.REFUSAL_PREFIX) }?.removePrefix(YmixRefusal.REFUSAL_PREFIX)
    val until = (error as? YmixRefusal)?.until
    if (reason == "cooldown" && until != null && serverNow != null && until > serverNow) {
        return UiText.Resource(Res.string.ymix_error_cooldown, minutesLabel(until - serverNow))
    }
    return reason?.let { refusalText(it, chat) }?.let { UiText.Resource(it) } ?: errorText(code)
}

private fun refusalText(reason: String, chat: Boolean): StringResource? = when (reason) {
    "unknown_room" -> Res.string.ymix_error_unknown_room
    "unauthorized" -> Res.string.ymix_error_signed_out
    "no_ticket" -> Res.string.ymix_error_no_ticket
    "refund_blocked" -> Res.string.ymix_error_refund_blocked
    "room_not_allowed" -> Res.string.ymix_error_room_not_allowed
    "vote_banned" -> Res.string.ymix_error_vote_banned
    "locked" -> Res.string.ymix_error_locked
    "cooldown" -> Res.string.ymix_error_cooldown_generic
    "not_found" -> Res.string.ymix_error_not_found
    "not_music" -> Res.string.ymix_error_not_music
    "too_short" -> Res.string.ymix_error_too_short
    "too_long" -> if (chat) Res.string.ymix_error_chat_too_long else Res.string.ymix_error_too_long
    "live" -> Res.string.ymix_error_live
    "age" -> Res.string.ymix_error_age
    "region" -> Res.string.ymix_error_region
    "blocked" -> Res.string.ymix_error_blocked
    "not_premium" -> Res.string.ymix_chat_premium_title
    "muted" -> Res.string.ymix_error_muted
    "too_fast" -> Res.string.ymix_error_too_fast
    "empty" -> Res.string.ymix_error_chat_empty
    "unknown_message" -> Res.string.ymix_error_unknown_message
    "too_many" -> Res.string.ymix_error_too_many
    "unavailable", "not_leader", "meta_required" -> Res.string.ymix_error_unavailable
    else -> null
}

internal fun formatCount(count: Int): String {
    val digits = count.toString()
    if (count < 1000) return digits
    return digits.reversed().chunked(3).joinToString(",").reversed()
}

/** Whole minutes, rounded up: "42 min". */
private fun minutesLabel(ms: Long): Int = ((ms + 59_999) / 60_000).toInt().coerceAtLeast(1)

private const val CLOCK_TICK_MS = 1_000L
