package io.ymusic.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.interaction.DragInteraction
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.ymusic_account_captcha_image
import io.ymusic.ui.resources.ymusic_account_captcha_intro
import io.ymusic.ui.resources.ymusic_account_captcha_slider
import io.ymusic.ui.resources.ymusic_account_captcha_title
import io.ymusic.ui.resources.ymusic_account_captcha_wrong
import io.ymusic.ui.resources.ymusic_account_verify
import io.ymusic.ymusicaccount.CaptchaAnswer
import io.ymusic.ymusicaccount.CaptchaChallenge
import io.ymusic.ymusicaccount.TrackPoint
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.decodeToImageBitmap
import org.jetbrains.compose.resources.stringResource
import projectcommon.log.captureUnlessEnvironmental
import kotlin.time.TimeSource

internal sealed interface CaptchaOutcome {
    /** Repeat the guarded call with [token]. */
    class Passed(val token: String) : CaptchaOutcome

    /** The ticket is spent: repeat the guarded call without a token, for a fresh 428 and ticket. */
    data object Renew : CaptchaOutcome

    data object Cancelled : CaptchaOutcome
}

/** A pending slider check for a 428's [ticket]; the caller awaits [answer]. */
internal class CaptchaRequest(val ticket: String) {
    val answer = CompletableDeferred<CaptchaOutcome>()
}

/**
 * The service's slider check: drag the piece into the gap. The drop x and the drag track go to the
 * service; a pass completes [request] with the token, a miss loads another puzzle for the same ticket.
 */
@Composable
internal fun YmusicCaptchaDialog(accounts: YmusicAccounts, logger: Logger?, request: CaptchaRequest) {
    val scope = rememberCoroutineScope()
    val log = remember(logger) { logger?.fork("ymusic-captcha") }
    var challenge by remember { mutableStateOf<CaptchaChallenge?>(null) }
    var error by remember { mutableStateOf<UiText?>(null) }
    var missed by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(true) }
    var dropX by remember { mutableFloatStateOf(0f) }
    val track = remember { mutableListOf<TrackPoint>() }
    var dragStart by remember { mutableStateOf<TimeSource.Monotonic.ValueTimeMark?>(null) }
    var moved by remember { mutableStateOf(false) }
    var dragged by remember { mutableStateOf(false) }
    val sliderInteractions = remember { MutableInteractionSource() }

    // Only a pointer drag submits on release; keys and taps move the piece and wait for Verify.
    LaunchedEffect(sliderInteractions) {
        sliderInteractions.interactions.collect { if (it is DragInteraction.Start) dragged = true }
    }

    suspend fun load() {
        busy = true
        error = null
        dropX = 0f
        track.clear()
        dragStart = null
        moved = false
        dragged = false
        try {
            challenge = accounts.captcha(request.ticket) ?: run {
                request.answer.complete(CaptchaOutcome.Renew)
                return
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log?.captureUnlessEnvironmental(e, "loading a captcha failed")
            error = accountErrorText(e)
        } finally {
            busy = false
        }
    }

    suspend fun submit(current: CaptchaChallenge) {
        busy = true
        try {
            when (val answer = accounts.solveCaptcha(current.id, dropX, track.toList())) {
                is CaptchaAnswer.Token -> request.answer.complete(CaptchaOutcome.Passed(answer.token))
                CaptchaAnswer.Wrong -> {
                    missed = true
                    load()
                }
                CaptchaAnswer.Expired -> load()
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log?.captureUnlessEnvironmental(e, "solving a captcha failed")
            error = accountErrorText(e)
            busy = false
        }
    }

    LaunchedEffect(request) { load() }

    ElevatedBarDialog(
        title = stringResource(Res.string.ymusic_account_captcha_title),
        onDismiss = { request.answer.complete(CaptchaOutcome.Cancelled) },
        canScrollBackward = false,
        canScrollForward = false,
        dismissOnClickOutside = false,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel)) { request.answer.complete(CaptchaOutcome.Cancelled) }
            TextButton(
                onClick = { challenge?.let { current -> scope.launch { submit(current) } } },
                enabled = moved && !busy,
                colors = ButtonDefaults.textButtonColors(contentColor = DesignColors.Accent),
            ) { Text(stringResource(Res.string.ymusic_account_verify)) }
        },
    ) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space16),
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
        ) {
            val current = challenge
            Text(
                stringResource(if (missed) Res.string.ymusic_account_captcha_wrong else Res.string.ymusic_account_captcha_intro),
                style = TextStyle(fontSize = 14.sp, color = if (missed) DesignColors.Ink else DesignColors.InkMuted),
            )
            if (current == null) {
                Box(Modifier.fillMaxWidth().aspectRatio(16f / 9f), contentAlignment = Alignment.Center) {
                    if (busy) CircularProgressIndicator()
                }
            } else {
                CaptchaPicture(current, dropX)
                val range = (current.width - current.pieceSize).toFloat()
                val sliderLabel = stringResource(Res.string.ymusic_account_captcha_slider)
                val focusManager = LocalFocusManager.current
                Slider(
                    value = dropX,
                    onValueChange = { x ->
                        val start = dragStart ?: TimeSource.Monotonic.markNow().also { dragStart = it }
                        dropX = x
                        moved = true
                        track += TrackPoint(start.elapsedNow().inWholeMilliseconds, x)
                    },
                    onValueChangeFinished = { if (dragged && track.isNotEmpty()) scope.launch { submit(current) } },
                    interactionSource = sliderInteractions,
                    valueRange = 0f..range,
                    enabled = !busy,
                    colors = SliderDefaults.colors(thumbColor = DesignColors.Accent, activeTrackColor = DesignColors.Accent),
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(48.dp)
                        .semantics { contentDescription = sliderLabel }
                        // The Slider takes Up/Down as value keys too, which traps a D-pad away from Verify.
                        .onPreviewKeyEvent { event ->
                            val direction = when (event.key) {
                                Key.DirectionUp -> FocusDirection.Up
                                Key.DirectionDown -> FocusDirection.Down
                                else -> return@onPreviewKeyEvent false
                            }
                            if (event.type == KeyEventType.KeyDown) focusManager.moveFocus(direction)
                            true
                        },
                )
            }
            error?.let {
                Text(it.resolve(), style = TextStyle(fontSize = 13.sp, color = MaterialTheme.colorScheme.error))
            }
        }
    }
}

@Composable
private fun CaptchaPicture(challenge: CaptchaChallenge, dropX: Float) {
    val picture = remember(challenge) { challenge.image.decodeToImageBitmap() }
    val piece = remember(challenge) { challenge.piece.decodeToImageBitmap() }
    BoxWithConstraints(
        Modifier
            .fillMaxWidth()
            .aspectRatio(challenge.width.toFloat() / challenge.height)
            .clip(RoundedCornerShape(12.dp)),
    ) {
        val unit = maxWidth / challenge.width
        Image(picture, stringResource(Res.string.ymusic_account_captcha_image), Modifier.fillMaxSize())
        Image(
            piece,
            contentDescription = null,
            modifier = Modifier
                .offset(x = unit * dropX, y = unit * challenge.pieceY)
                .size(unit * challenge.pieceSize),
        )
    }
}
