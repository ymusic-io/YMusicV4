package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.outlined.Logout
import androidx.compose.material.icons.automirrored.outlined.OpenInNew
import androidx.compose.material.icons.automirrored.outlined.ReceiptLong
import androidx.compose.material.icons.automirrored.outlined.Undo
import androidx.compose.material.icons.outlined.CardGiftcard
import androidx.compose.material.icons.outlined.ConfirmationNumber
import androidx.compose.material.icons.outlined.Devices
import androidx.compose.material.icons.outlined.Edit
import androidx.compose.material.icons.outlined.Headphones
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.LocalCafe
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material.icons.outlined.MailOutline
import androidx.compose.material.icons.outlined.Sensors
import androidx.compose.material.icons.outlined.Smartphone
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.compose.material.icons.outlined.WarningAmber
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentDataType
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalAutofillManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDataType
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.settings.AppSettings
import io.ymusic.settings.flow
import io.ymusic.settings.put
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_back
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.dialog_save
import io.ymusic.ui.resources.remote_control_allow
import io.ymusic.ui.resources.remote_control_allow_hint
import io.ymusic.ui.resources.remote_control_allow_hint_tv
import io.ymusic.ui.resources.remote_control_by
import io.ymusic.ui.resources.retry
import io.ymusic.ui.resources.ymix_claim_title
import io.ymusic.ui.resources.ymix_coffee_count
import io.ymusic.ui.resources.ymix_coffee_manage
import io.ymusic.ui.resources.ymix_coffee_monthly_count
import io.ymusic.ui.resources.ymix_coffee_thanks_monthly
import io.ymusic.ui.resources.ymix_history_bought
import io.ymusic.ui.resources.ymix_history_empty
import io.ymusic.ui.resources.ymix_history_gift
import io.ymusic.ui.resources.ymix_history_purchases
import io.ymusic.ui.resources.ymix_history_purchases_sub
import io.ymusic.ui.resources.ymix_history_refund_purchase
import io.ymusic.ui.resources.ymix_history_station
import io.ymusic.ui.resources.ymix_history_tickets
import io.ymusic.ui.resources.ymix_history_today
import io.ymusic.ui.resources.ymix_history_yesterday
import io.ymusic.ui.resources.ymix_new_station
import io.ymusic.ui.resources.ymix_premium
import io.ymusic.ui.resources.ymix_premium_pitch
import io.ymusic.ui.resources.ymix_purchase_added
import io.ymusic.ui.resources.ymix_purchase_ended
import io.ymusic.ui.resources.ymix_purchase_refunded
import io.ymusic.ui.resources.ymix_purchases_note
import io.ymusic.ui.resources.ymix_store_get_more
import io.ymusic.ui.resources.ymix_ticket_count
import io.ymusic.ui.resources.ymusic_account_add_email
import io.ymusic.ui.resources.ymusic_account_change_email
import io.ymusic.ui.resources.ymusic_account_change_password
import io.ymusic.ui.resources.ymusic_account_code
import io.ymusic.ui.resources.ymusic_account_code_sent
import io.ymusic.ui.resources.ymusic_account_confirm_password
import io.ymusic.ui.resources.ymusic_account_current_password
import io.ymusic.ui.resources.ymusic_account_delete
import io.ymusic.ui.resources.ymusic_account_delete_confirm
import io.ymusic.ui.resources.ymusic_account_edit_nickname
import io.ymusic.ui.resources.ymusic_account_email
import io.ymusic.ui.resources.ymusic_account_email_hint
import io.ymusic.ui.resources.ymusic_account_email_optional
import io.ymusic.ui.resources.ymusic_account_email_pending
import io.ymusic.ui.resources.ymusic_account_email_verified
import io.ymusic.ui.resources.ymusic_account_email_warning
import io.ymusic.ui.resources.ymusic_account_enter_code
import io.ymusic.ui.resources.ymusic_account_error_bad_credentials
import io.ymusic.ui.resources.ymusic_account_error_code_expired
import io.ymusic.ui.resources.ymusic_account_error_code_wrong
import io.ymusic.ui.resources.ymusic_account_error_email_taken
import io.ymusic.ui.resources.ymusic_account_error_invalid_email
import io.ymusic.ui.resources.ymusic_account_error_invalid_username
import io.ymusic.ui.resources.ymusic_account_error_mail
import io.ymusic.ui.resources.ymusic_account_error_nickname_characters
import io.ymusic.ui.resources.ymusic_account_error_nickname_length
import io.ymusic.ui.resources.ymusic_account_error_nickname_not_allowed
import io.ymusic.ui.resources.ymusic_account_error_nickname_taken
import io.ymusic.ui.resources.ymusic_account_error_not_verified
import io.ymusic.ui.resources.ymusic_account_error_password_mismatch
import io.ymusic.ui.resources.ymusic_account_error_reserved_username
import io.ymusic.ui.resources.ymusic_account_error_signed_out
import io.ymusic.ui.resources.ymusic_account_error_too_many
import io.ymusic.ui.resources.ymusic_account_error_too_soon
import io.ymusic.ui.resources.ymusic_account_error_username_taken
import io.ymusic.ui.resources.ymusic_account_error_weak_password
import io.ymusic.ui.resources.ymusic_account_forgot
import io.ymusic.ui.resources.ymusic_account_hide_password
import io.ymusic.ui.resources.ymusic_account_new_password
import io.ymusic.ui.resources.ymusic_account_nickname
import io.ymusic.ui.resources.ymusic_account_nickname_edit_hint
import io.ymusic.ui.resources.ymusic_account_nickname_hint
import io.ymusic.ui.resources.ymusic_account_nickname_next
import io.ymusic.ui.resources.ymusic_account_nickname_reset
import io.ymusic.ui.resources.ymusic_account_password
import io.ymusic.ui.resources.ymusic_account_password_changed
import io.ymusic.ui.resources.ymusic_account_password_hint
import io.ymusic.ui.resources.ymusic_account_recover_code_sent
import io.ymusic.ui.resources.ymusic_account_recover_intro
import io.ymusic.ui.resources.ymusic_account_recovery_email
import io.ymusic.ui.resources.ymusic_account_resend_code
import io.ymusic.ui.resources.ymusic_account_resend_in
import io.ymusic.ui.resources.ymusic_account_reset_note
import io.ymusic.ui.resources.ymusic_account_section_sign_in
import io.ymusic.ui.resources.ymusic_account_section_tickets
import io.ymusic.ui.resources.ymusic_account_send_code
import io.ymusic.ui.resources.ymusic_account_set_password
import io.ymusic.ui.resources.ymusic_account_show_password
import io.ymusic.ui.resources.ymusic_account_sign_in
import io.ymusic.ui.resources.ymusic_account_sign_in_here
import io.ymusic.ui.resources.ymusic_account_sign_in_subtitle
import io.ymusic.ui.resources.ymusic_account_sign_out
import io.ymusic.ui.resources.ymusic_account_sign_up
import io.ymusic.ui.resources.ymusic_account_sign_up_subtitle
import io.ymusic.ui.resources.ymusic_account_signed_up_mail_failed
import io.ymusic.ui.resources.ymusic_account_start_body
import io.ymusic.ui.resources.ymusic_account_start_note
import io.ymusic.ui.resources.ymusic_account_start_title
import io.ymusic.ui.resources.ymusic_account_title
import io.ymusic.ui.resources.ymusic_account_to_sign_in
import io.ymusic.ui.resources.ymusic_account_username
import io.ymusic.ui.resources.ymusic_account_username_hint
import io.ymusic.ui.resources.ymusic_account_username_or_email
import io.ymusic.ui.resources.ymusic_account_verify
import io.ymusic.ymix.YmixMe
import io.ymusic.ymix.YmixPage
import io.ymusic.ymix.YmixProductGroup
import io.ymusic.ymix.YmixProductKind
import io.ymusic.ymix.YmixPurchaseEntry
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixStore
import io.ymusic.ymix.YmixTicketEntry
import io.ymusic.ymusicaccount.CaptchaRequired
import io.ymusic.ymusicaccount.YmusicAccount
import io.ymusic.ymusicaccount.YmusicAccountRefusal
import io.ymusic.ymusicaccount.YmusicAccountRules
import io.ymusic.ymusicaccount.YmusicAccountState
import io.ymusic.ymusicaccount.YmusicAccounts
import kmpcommon.firstCodePoint
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.datetime.DateTimeUnit
import kotlinx.datetime.Instant
import kotlinx.datetime.LocalDate
import kotlinx.datetime.TimeZone
import kotlinx.datetime.minus
import kotlinx.datetime.toLocalDateTime
import org.jetbrains.compose.resources.StringResource
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource
import projectcommon.error.errorCode
import projectcommon.log.captureUnlessEnvironmental
import kotlin.time.Clock
import kotlin.time.Duration.Companion.minutes
import kotlin.time.TimeSource

/** What the account page shows of ymix when opened from a room: the badge, the tickets, and the store. */
internal class AccountYmix(
    val me: YmixMe?,
    val onGetMore: (() -> Unit)?,
    val store: YmixStore?,
    /** Opens "Claim Premium" again ([SupporterClaim.putOff]). */
    val onClaimPremium: (() -> Unit)?,
)

private enum class AccountPage { START, SIGN_IN, SIGN_UP, RECOVER, ACCOUNT, BIND_EMAIL, CHANGE_PASSWORD, DELETE, TICKET_HISTORY, PURCHASES }

private val SIGNED_IN_PAGES = setOf(
    AccountPage.ACCOUNT,
    AccountPage.BIND_EMAIL,
    AccountPage.CHANGE_PASSWORD,
    AccountPage.DELETE,
    AccountPage.TICKET_HISTORY,
    AccountPage.PURCHASES,
)

/**
 * The account pages over the app: full screen on a phone, a panel on a wide window. With [purchases] (Android) they show
 * the phone's monthly coffee where it is the account's, and Google Play's page of a monthly coffee in Purchases.
 */
@Composable
internal fun YmusicAccountDialog(
    accounts: YmusicAccounts,
    logger: Logger?,
    closeOnSignIn: Boolean,
    startOnEmail: Boolean = false,
    ymix: AccountYmix? = null,
    purchases: YmixPurchases? = null,
    onDismiss: () -> Unit,
) = YmusicAccountPages(accounts, logger, startOnEmail, ymix, purchases, closeOnSignIn, onDismiss) { onBack, wide, content -> AccountSheet(onBack, wide, content) }

/**
 * The account pages in a screen's place, as Search opens in Discover: each page's back arrow and title take the app bar,
 * the page fills the content area above the mini player, and back steps back through the pages.
 */
@Composable
internal fun YmusicAccountInScreen(
    accounts: YmusicAccounts,
    logger: Logger?,
    startOnEmail: Boolean,
    ymix: AccountYmix?,
    purchases: YmixPurchases?,
    closeOnSignIn: Boolean,
    onClose: () -> Unit,
) = YmusicAccountPages(accounts, logger, startOnEmail, ymix, purchases, closeOnSignIn, onClose) { onBack, wide, content ->
    PlatformBackHandler(enabled = true, onBack = onBack)
    CompositionLocalProvider(LocalAccountInScreen provides true) {
        Box(Modifier.fillMaxSize().background(DesignColors.Surface).padding(bottom = LocalMiniPlayerInset.current), contentAlignment = Alignment.TopCenter) {
            Box(Modifier.widthIn(max = if (wide) AccountMetrics.WidePageWidth else AccountMetrics.ScreenMaxWidth).fillMaxSize()) { content() }
        }
    }
}

/** Set by [YmusicAccountInScreen]: a page puts its back arrow and title in the app bar instead of its own row. */
private val LocalAccountInScreen = staticCompositionLocalOf { false }

/** In a screen, the app bar lifts while the page is scrolled, as on every screen. */
@Composable
private fun TrackPageScroll(scrolled: () -> Boolean) {
    if (LocalAccountInScreen.current) TrackScroll(scrolled)
}

/**
 * The ymusic account as pages: the start page leading to create / sign in / recover while signed out, the account and its
 * settings while signed in ([startOnEmail] opens on adding an email), hosted by [container] with what back does and
 * whether the page needs more than a phone's width. Opened
 * signed out with [closeOnSignIn] (to sign in for what the opener does next: a vote, a purchase), they close once signed
 * in instead of going on to the account. A call the service guards with a captcha opens [YmusicCaptchaDialog] over it and
 * continues once solved. Signed out on a page of the account, they close, that page on show until they have.
 */
@Composable
private fun YmusicAccountPages(
    accounts: YmusicAccounts,
    logger: Logger?,
    startOnEmail: Boolean,
    ymix: AccountYmix?,
    purchases: YmixPurchases?,
    closeOnSignIn: Boolean,
    onDismiss: () -> Unit,
    container: @Composable (onBack: () -> Unit, wide: Boolean, content: @Composable () -> Unit) -> Unit,
) {
    val state by accounts.state.collectAsStateWithLifecycle()
    val first = when {
        state !is YmusicAccountState.SignedIn -> AccountPage.START
        startOnEmail -> AccountPage.BIND_EMAIL
        else -> AccountPage.ACCOUNT
    }
    var page by remember { mutableStateOf(first) }
    val openedSignedOut = remember { first == AccountPage.START }
    var notice by remember { mutableStateOf<UiText?>(null) }
    var captcha by remember { mutableStateOf<CaptchaRequest?>(null) }
    val log = remember(logger) { logger?.fork("ymusic-account") }

    LaunchedEffect(state) {
        if (state is YmusicAccountState.SignedOut && page in SIGNED_IN_PAGES) onDismiss()
    }

    suspend fun solveCaptcha(ticket: String): CaptchaOutcome {
        val request = CaptchaRequest(ticket)
        captcha = request
        try {
            return request.answer.await()
        } finally {
            captcha = null
        }
    }

    val context = AccountContext(accounts, log, ::solveCaptcha)
    val signedInAccount = (state as? YmusicAccountState.SignedIn)?.account
    var lastAccount by remember { mutableStateOf(signedInAccount) }
    if (signedInAccount != null) lastAccount = signedInAccount
    val account = lastAccount
    val autofill = LocalAutofillManager.current
    val back: () -> Unit = {
        // What was typed goes no further: a password manager is not to offer saving it.
        autofill?.cancel()
        when (page) {
            first -> onDismiss()
            AccountPage.SIGN_IN, AccountPage.SIGN_UP -> page = AccountPage.START
            AccountPage.RECOVER -> page = AccountPage.SIGN_IN
            AccountPage.BIND_EMAIL, AccountPage.CHANGE_PASSWORD, AccountPage.DELETE, AccountPage.TICKET_HISTORY, AccountPage.PURCHASES ->
                page = AccountPage.ACCOUNT
            AccountPage.START, AccountPage.ACCOUNT -> onDismiss()
        }
    }
    val signedInFromSignedOut: () -> Unit = {
        notice = null
        if (closeOnSignIn && openedSignedOut) onDismiss() else page = AccountPage.ACCOUNT
    }
    container(back, page == AccountPage.SIGN_IN && qrBesideSignInForm()) {
        when {
            page == AccountPage.SIGN_UP -> SignUpPage(
                context,
                back,
                toSignIn = {
                    autofill?.cancel()
                    page = AccountPage.SIGN_IN
                },
            ) { mailFailed ->
                if (mailFailed) {
                    notice = UiText.Resource(Res.string.ymusic_account_signed_up_mail_failed)
                    page = AccountPage.ACCOUNT
                } else {
                    signedInFromSignedOut()
                }
            }
            page == AccountPage.RECOVER -> RecoverPage(context, back, onRecovered = signedInFromSignedOut)
            page == AccountPage.SIGN_IN -> SignInPage(
                context,
                back,
                onSignedIn = signedInFromSignedOut,
                toSignUp = { page = AccountPage.SIGN_UP },
                toRecover = { page = AccountPage.RECOVER },
            )
            page == AccountPage.START -> StartPage(
                back,
                toSignUp = { page = AccountPage.SIGN_UP },
                toSignIn = { page = AccountPage.SIGN_IN },
            )
            account == null -> Unit
            page == AccountPage.BIND_EMAIL -> BindEmailPage(context, account, back) { page = AccountPage.ACCOUNT }
            page == AccountPage.CHANGE_PASSWORD -> ChangePasswordPage(context, account, back) {
                notice = UiText.Resource(Res.string.ymusic_account_password_changed)
                page = AccountPage.ACCOUNT
            }
            page == AccountPage.DELETE -> DeletePage(context, back, onDeleted = onDismiss)
            page == AccountPage.TICKET_HISTORY && ymix?.store != null -> TicketHistoryPage(ymix, ymix.store, log, back)
            page == AccountPage.PURCHASES && ymix?.store != null -> PurchasesPage(ymix.store, purchases, log, back)
            else -> AccountOverview(
                context,
                account,
                ymix,
                purchases,
                notice,
                back,
                toBindEmail = {
                    notice = null
                    page = AccountPage.BIND_EMAIL
                },
                toChangePassword = {
                    notice = null
                    page = AccountPage.CHANGE_PASSWORD
                },
                toDelete = {
                    notice = null
                    page = AccountPage.DELETE
                },
                toTicketHistory = { page = AccountPage.TICKET_HISTORY },
                toPurchases = { page = AccountPage.PURCHASES },
            )
        }
    }
    captcha?.let { YmusicCaptchaDialog(accounts, logger, it) }
}

/**
 * The pages' window: the whole screen below [ACCOUNT_PANEL_FROM] wide or for a [wide] page (two panes, centred at
 * [AccountMetrics.WidePageWidth] at most), else a panel in the middle. Back / outside goes [onBack].
 */
@Composable
internal fun AccountSheet(onBack: () -> Unit, wide: Boolean = false, content: @Composable () -> Unit) {
    Dialog(onDismissRequest = onBack, properties = wideDialogProperties(dismissOnClickOutside = false)) {
        DialogVolumeKeys()
        BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            val fullScreen = wide || maxWidth < ACCOUNT_PANEL_FROM
            Surface(
                color = DesignColors.Surface,
                shape = if (fullScreen) RectangleShape else RoundedCornerShape(AccountMetrics.PanelCorner),
                modifier = if (fullScreen) {
                    Modifier.fillMaxSize()
                } else {
                    Modifier.width(AccountMetrics.PanelWidth).height(minOf(AccountMetrics.PanelHeight, maxHeight * 0.92f))
                },
            ) {
                Box(if (fullScreen) Modifier.safeDrawingPadding() else Modifier, contentAlignment = Alignment.TopCenter) {
                    Box(if (wide) Modifier.widthIn(max = AccountMetrics.WidePageWidth).fillMaxSize() else Modifier) { content() }
                }
            }
        }
    }
}

private val ACCOUNT_PANEL_FROM = 600.dp

/** Sizes from the account design (ymix full flow, screens 3, 4, 10 and 11). */
private object AccountMetrics {
    val PanelWidth = 420.dp
    val PanelHeight = 780.dp
    val PanelCorner = 16.dp

    /** In a screen: the pages keep a phone's width, centred, on a wide window. */
    val ScreenMaxWidth = 560.dp

    /** A page of two panes (a TV's sign-in): within a 960dp TV screen, and beside its collapsed rail in a screen. */
    val WidePageWidth = 880.dp
    val FieldHeight = 52.dp
    val FieldCorner = 12.dp
    val ButtonHeight = 52.dp
    val RowHeight = 56.dp
    val Avatar = 56.dp
    val RowIcon = 22.dp
    val CodeBoxWidth = 46.dp
    val CodeBoxHeight = 56.dp
    val StepHeight = 4.dp
    val CardCorner = 14.dp
    val NicknameEditIcon = 18.dp
    val NicknameEditHit = 36.dp
    val NicknameDialogWidth = 420.dp
    val PremiumPlate = 34.dp
    val PremiumIcon = 18.dp
    val HistoryArt = 40.dp
    val HistoryArtIcon = 20.dp
    val HistoryAmount = 40.dp
    val PurchaseRowHeight = 64.dp
    val CoffeeCorner = 16.dp
    val CoffeePlate = 36.dp
    val ManageHeight = 44.dp
    val ManageIcon = 16.dp

    /** Delete account stands well apart from the rows above it, so it is not hit by mistake. */
    val DeleteGap = 100.dp

    /** Off the spacing scale: the design's page inset and gaps. */
    val PageInset = 24.dp
    val RowInset = 20.dp
    val FormTop = 28.dp
    val FormGap = 18.dp
    val StartGap = 12.dp

    /** The start page keeps a phone's height, centred, on a tall window. */
    val StartMaxHeight = 900.dp
    val TopBarPill = 36.dp

    /** The start page's picture: below [PictureMin] of free height it is left out. */
    val PictureMin = 160.dp
    val PictureInset = 10.dp
    val PictureThumb = 56.dp
}

/** One page: the back arrow (and [title], and [trailing] at the bar's end), the scrolling [content], then [footer] held at the bottom. */
@Composable
private fun AccountPageFrame(
    title: String?,
    onBack: () -> Unit,
    trailing: (@Composable () -> Unit)? = null,
    footer: (@Composable ColumnScope.() -> Unit)? = null,
    scroll: Boolean = true,
    backFocus: FocusRequester? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val inScreen = LocalAccountInScreen.current
    val backModifier = backFocus?.let { Modifier.focusRequester(it) } ?: Modifier
    ReplaceAppBar(enabled = inScreen) {
        ElevatedBarColumn {
            AppBarRow {
                ActionIcon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(Res.string.cd_back), backModifier, onClick = onBack)
                if (title != null) AppBarTitle(title) else Spacer(Modifier.weight(1f))
                trailing?.invoke()
            }
        }
    }
    Column(Modifier.fillMaxSize()) {
        if (!inScreen) {
            Row(
                Modifier.appBarRow(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
            ) {
                ActionIcon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(Res.string.cd_back), backModifier, tint = DesignColors.Ink, onClick = onBack)
                if (title != null) {
                    Text(
                        title,
                        style = TextStyle(fontSize = 18.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong),
                        modifier = Modifier.weight(1f).semantics { heading() },
                    )
                } else {
                    Spacer(Modifier.weight(1f))
                }
                trailing?.invoke()
            }
        }
        val footerBlock: (@Composable () -> Unit)? = footer?.let {
            {
                Column(
                    Modifier.fillMaxWidth().padding(start = AccountMetrics.PageInset, end = AccountMetrics.PageInset, top = DesignSpacing.Space8, bottom = AccountMetrics.FormTop),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
                    content = it,
                )
            }
        }
        if (scroll) {
            // The footer scrolls with the page, held at its foot while there is room: pinned, the keyboard would push it over the fields.
            val scrollState = rememberScrollState()
            TrackPageScroll { scrollState.canScrollBackward }
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                val viewport = maxHeight
                Column(Modifier.fillMaxSize().verticalScroll(scrollState)) {
                    Column(Modifier.fillMaxWidth().heightIn(min = viewport), verticalArrangement = Arrangement.SpaceBetween) {
                        Column(Modifier.fillMaxWidth(), content = content)
                        footerBlock?.invoke()
                    }
                }
            }
        } else {
            Column(Modifier.weight(1f).fillMaxWidth(), content = content)
            footerBlock?.invoke()
        }
    }
}

@Composable
private fun PageHeading(title: String, subtitle: String?) {
    Column(
        Modifier.fillMaxWidth().padding(start = AccountMetrics.PageInset, end = AccountMetrics.PageInset, top = DesignSpacing.Space8),
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Text(title, style = TextStyle(fontSize = 26.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong), modifier = Modifier.semantics { heading() })
        subtitle?.let { Text(it, style = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, color = DesignColors.InkMuted)) }
    }
}

/** A page's fields and buttons; [compact] tightens their rhythm to fit beside another pane on a TV's height. */
@Composable
private fun Form(compact: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth().padding(
            start = AccountMetrics.PageInset,
            end = AccountMetrics.PageInset,
            top = if (compact) DesignSpacing.Space16 else AccountMetrics.FormTop,
            bottom = if (compact) DesignSpacing.Space16 else DesignSpacing.Space24,
        ),
        verticalArrangement = Arrangement.spacedBy(if (compact) DesignSpacing.Space16 else AccountMetrics.FormGap),
        content = content,
    )
}

/**
 * What a field holds: the keyboard it opens and what a password manager is told. The "new" hints come with the plain
 * ones because Bitwarden reads only those.
 */
private enum class FieldKind(
    val keyboard: KeyboardType,
    val contentType: ContentType?,
    val capitalization: KeyboardCapitalization = KeyboardCapitalization.None,
) {
    NICKNAME(KeyboardType.Text, null, KeyboardCapitalization.Words),
    USERNAME(KeyboardType.Ascii, ContentType.NewUsername + ContentType.Username),
    USERNAME_OR_EMAIL(KeyboardType.Email, ContentType.Username + ContentType.EmailAddress),
    EMAIL(KeyboardType.Email, ContentType.EmailAddress),
    PASSWORD(KeyboardType.Password, ContentType.Password),
    NEW_PASSWORD(KeyboardType.Password, ContentType.NewPassword + ContentType.Password),
    ;

    val secret: Boolean get() = this == PASSWORD || this == NEW_PASSWORD
}

/** A field's keyboard action: on to the [next] field, else [onDone] with the keyboard put away. */
private fun fieldActions(next: FocusRequester?, onDone: (() -> Unit)?) = KeyboardActions(
    onNext = { next?.requestFocus() },
    onDone = {
        defaultKeyboardAction(ImeAction.Done)
        onDone?.invoke()
    },
)

private fun fieldAction(next: FocusRequester?): ImeAction = if (next != null) ImeAction.Next else ImeAction.Done

/**
 * A labelled box field, the label above (unless [labelShown] is false: a dialog titled by it) and [hint] (or [error],
 * red) under it; a secret [kind] adds the show/hide eye, [counter] a count at its end. The keyboard's action goes to the
 * field that [next] focuses, or is [onDone].
 */
@Composable
private fun LabeledField(
    label: String,
    value: String,
    onChange: (String) -> Unit,
    kind: FieldKind,
    hint: String? = null,
    error: UiText? = null,
    focus: FocusRequester = remember { FocusRequester() },
    next: FocusRequester? = null,
    onDone: (() -> Unit)? = null,
    autoFocus: Boolean = false,
    counter: String? = null,
    labelShown: Boolean = true,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val password = kind.secret
    var shown by remember { mutableStateOf(false) }
    if (autoFocus) LaunchedEffect(Unit) { focus.requestFocus() }
    val errorColor = MaterialTheme.colorScheme.error
    val edge = when {
        error != null -> errorColor
        focused -> YmixAccent
        else -> DesignColors.OutlineSoft
    }
    val shape = RoundedCornerShape(AccountMetrics.FieldCorner)
    Column(verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
        if (labelShown) Text(label, style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Medium, color = DesignColors.InkSecondary))
        BasicTextField(
            value = value,
            onValueChange = onChange,
            singleLine = true,
            textStyle = TextStyle(fontSize = 16.sp, color = DesignColors.Ink),
            cursorBrush = SolidColor(YmixAccent),
            visualTransformation = if (password && !shown) PasswordVisualTransformation() else VisualTransformation.None,
            keyboardOptions = KeyboardOptions(
                capitalization = kind.capitalization,
                autoCorrectEnabled = false,
                keyboardType = kind.keyboard,
                imeAction = fieldAction(next),
            ),
            keyboardActions = fieldActions(next, onDone),
            interactionSource = interaction,
            modifier = Modifier.fillMaxWidth().focusRequester(focus).semantics {
                contentDescription = label
                kind.contentType?.let { contentType = it }
            },
            decorationBox = { inner ->
                Row(
                    Modifier.fillMaxWidth().height(AccountMetrics.FieldHeight).clip(shape).background(DesignColors.Surface)
                        .border(if (focused || error != null) 2.dp else 1.dp, edge, shape)
                        .padding(start = DesignSpacing.Space16, end = if (password) DesignSpacing.Space4 else DesignSpacing.Space16),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.weight(1f)) { inner() }
                    counter?.let {
                        Text(it, style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft, fontFeatureSettings = "tnum"), modifier = Modifier.padding(start = DesignSpacing.Space8))
                    }
                    if (password) {
                        ActionIcon(
                            if (shown) Icons.Outlined.VisibilityOff else Icons.Outlined.Visibility,
                            stringResource(if (shown) Res.string.ymusic_account_hide_password else Res.string.ymusic_account_show_password),
                            iconSize = AccountMetrics.RowIcon,
                            hitSize = 44.dp,
                            tint = DesignColors.InkMuted,
                        ) { shown = !shown }
                    }
                }
            },
        )
        val note = error?.resolve() ?: hint
        note?.let {
            Text(it, style = TextStyle(fontSize = 12.sp, lineHeight = 17.sp, color = if (error != null) errorColor else DesignColors.InkSoft))
        }
    }
}

/** The page's main action, a full-width pill; a spinner while [busy]. */
@Composable
private fun PillButton(
    text: String,
    enabled: Boolean,
    busy: Boolean = false,
    destructive: Boolean = false,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val fill = if (destructive) MaterialTheme.colorScheme.error else YmixAccent
    val ink = if (destructive) MaterialTheme.colorScheme.onError else OnYmixAccent
    val shape = RoundedCornerShape(50)
    Box(
        modifier.fillMaxWidth().height(AccountMetrics.ButtonHeight).focusClip(shape)
            .background(if (enabled) fill else fill.copy(alpha = 0.38f))
            .clickable(enabled = enabled && !busy, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        if (busy) {
            CircularProgressIndicator(Modifier.size(22.dp), color = ink, strokeWidth = 2.dp)
        } else {
            Text(text, style = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.Medium, color = ink))
        }
    }
}

/** A pill of only its [edge]: a page's second action, or one in the top bar. [modifier] sizes it. */
@Composable
private fun OutlinedPill(text: String, style: TextStyle, edge: Color, modifier: Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(50)
    Box(
        modifier.focusClip(shape).border(1.5.dp, edge, shape)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = DesignSpacing.Space16),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun TextLink(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, onClick: () -> Unit) {
    Text(
        text,
        style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium, color = if (enabled) YmixAccent else DesignColors.InkSoft),
        modifier = modifier.bleed(DesignSpacing.Space8 - DesignSpacing.Space2, 0.dp).focusClip(RoundedCornerShape(6.dp))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick).padding(DesignSpacing.Space8),
    )
}

@Composable
private fun ErrorLine(error: UiText?) {
    error?.let { Text(it.resolve(), style = TextStyle(fontSize = 13.sp, color = MaterialTheme.colorScheme.error)) }
}

/** What every page needs: the account, a logger, and a way to ask for a solved captcha. */
private class AccountContext(
    val accounts: YmusicAccounts,
    val log: Logger?,
    val solveCaptcha: suspend (ticket: String) -> CaptchaOutcome,
)

/**
 * Runs one account action: [busy] while it runs, the failure worded into [onError]. A refusal is an
 * answer, not a fault; anything else is logged where it was caught.
 */
private suspend fun AccountContext.attempt(
    what: String,
    setBusy: (Boolean) -> Unit,
    onError: (UiText) -> Unit,
    block: suspend () -> Unit,
) {
    setBusy(true)
    try {
        block()
    } catch (e: CancellationException) {
        throw e
    } catch (e: YmusicAccountRefusal) {
        onError(accountErrorText(e))
    } catch (e: Exception) {
        log?.captureUnlessEnvironmental(e, "ymusic account: $what failed")
        onError(accountErrorText(e))
    } finally {
        setBusy(false)
    }
}

/** A failure for the user: a refusal reason as its own sentence, otherwise network / "Something went wrong (E…)". */
internal fun accountErrorText(error: Throwable): UiText {
    val code = error.errorCode() ?: "E93006"
    val reason = code.takeIf { it.startsWith(YmusicAccountRefusal.REFUSAL_PREFIX) }?.removePrefix(YmusicAccountRefusal.REFUSAL_PREFIX)
    return reason?.let(::refusalText)?.let { UiText.Resource(it) } ?: errorText(code)
}

private fun refusalText(reason: String): StringResource? = when (reason) {
    "invalid_username" -> Res.string.ymusic_account_error_invalid_username
    "reserved_username" -> Res.string.ymusic_account_error_reserved_username
    "invalid_email" -> Res.string.ymusic_account_error_invalid_email
    "username_taken" -> Res.string.ymusic_account_error_username_taken
    "nickname_length" -> Res.string.ymusic_account_error_nickname_length
    "nickname_characters" -> Res.string.ymusic_account_error_nickname_characters
    "nickname_taken" -> Res.string.ymusic_account_error_nickname_taken
    "nickname_not_allowed" -> Res.string.ymusic_account_error_nickname_not_allowed
    "bad_credentials" -> Res.string.ymusic_account_error_bad_credentials
    "too_many" -> Res.string.ymusic_account_error_too_many
    "too_soon" -> Res.string.ymusic_account_error_too_soon
    "code_wrong" -> Res.string.ymusic_account_error_code_wrong
    "code_expired" -> Res.string.ymusic_account_error_code_expired
    "email_taken" -> Res.string.ymusic_account_error_email_taken
    "mail_unavailable", "mail_failed" -> Res.string.ymusic_account_error_mail
    "unauthorized" -> Res.string.ymusic_account_error_signed_out
    else -> null
}

/** The first page signed out: why an account, and both ways in. */
@Composable
private fun StartPage(onBack: () -> Unit, toSignUp: () -> Unit, toSignIn: () -> Unit) {
    AccountPageFrame(title = null, onBack = onBack, scroll = false) {
        val scrollState = rememberScrollState()
        TrackPageScroll { scrollState.canScrollBackward }
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), contentAlignment = Alignment.Center) {
            val height = minOf(maxHeight, AccountMetrics.StartMaxHeight)
            Column(Modifier.fillMaxWidth().height(height).verticalScroll(scrollState).heightIn(min = height)) {
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                    if (maxHeight >= AccountMetrics.PictureMin) StationsPicture()
                }
                Column(
                    Modifier.fillMaxWidth()
                        .padding(start = AccountMetrics.PageInset, end = AccountMetrics.PageInset, top = DesignSpacing.Space8, bottom = DesignSpacing.Space32),
                    verticalArrangement = Arrangement.spacedBy(AccountMetrics.StartGap),
                ) {
                    YmixMark(22.sp)
                    Text(
                        stringResource(Res.string.ymusic_account_start_title),
                        style = TextStyle(fontSize = 32.sp, lineHeight = 36.sp, fontWeight = FontWeight.Black, color = DesignColors.InkStrong),
                        modifier = Modifier.semantics { heading() },
                    )
                    Text(
                        stringResource(Res.string.ymusic_account_start_body),
                        style = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, color = DesignColors.InkMuted),
                        modifier = Modifier.padding(bottom = AccountMetrics.StartGap),
                    )
                    val createFocus = remember { FocusRequester() }
                    if (!platformUsesTouch) LaunchedEffect(Unit) { createFocus.requestFocus() }
                    PillButton(stringResource(Res.string.ymusic_account_sign_up), enabled = true, modifier = Modifier.focusRequester(createFocus), onClick = toSignUp)
                    OutlinedPill(
                        stringResource(Res.string.ymusic_account_sign_in),
                        TextStyle(fontSize = 16.sp, fontWeight = FontWeight.Medium, color = DesignColors.InkStrong),
                        edge = DesignColors.Outline,
                        modifier = Modifier.fillMaxWidth().height(AccountMetrics.ButtonHeight),
                        onClick = toSignIn,
                    )
                    Text(
                        stringResource(Res.string.ymusic_account_start_note),
                        style = TextStyle(fontSize = 13.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
    }
}

/** A card of [StationsPicture]: its listeners, its picture's hue, and the widths of the bars for its title, creator and song. */
private class PictureStation(val listeners: Int, val hue: Float, val title: Float, val creator: Float, val song: Float)

private val PICTURE_STATIONS = listOf(
    PictureStation(187, hue = 205f, title = 0.62f, creator = 0.34f, song = 0.86f),
    PictureStation(152, hue = 28f, title = 0.48f, creator = 0.40f, song = 0.70f),
    PictureStation(97, hue = 160f, title = 0.58f, creator = 0.30f, song = 0.92f),
    PictureStation(64, hue = 320f, title = 0.40f, creator = 0.36f, song = 0.64f),
    PictureStation(41, hue = 45f, title = 0.52f, creator = 0.28f, song = 0.78f),
)

/** A decoration: a station list like ymix's, its first one the visitor's own to be, fading out at its foot. */
@Composable
private fun StationsPicture() {
    // A picture's numbers don't grow with the font size.
    CompositionLocalProvider(LocalDensity provides Density(LocalDensity.current.density)) {
        Column(
            Modifier.fillMaxWidth().a11ySilent()
                .graphicsLayer(compositingStrategy = CompositingStrategy.Offscreen, clip = true)
                .drawWithContent {
                    drawContent()
                    drawRect(Brush.verticalGradient(0.45f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
                }
                .wrapContentHeight(Alignment.Top, unbounded = true)
                .padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8),
            verticalArrangement = Arrangement.spacedBy(AccountMetrics.PictureInset),
        ) {
            PICTURE_STATIONS.forEachIndexed { index, station -> PictureCard(station, first = index == 0) }
        }
    }
}

@Composable
private fun PictureCard(station: PictureStation, first: Boolean) {
    val card = RoundedCornerShape(StationMetrics.CardCorner)
    Row(
        Modifier.fillMaxWidth()
            .then(if (first) Modifier.clip(card).background(YmixAccentSoft).border(1.5.dp, YmixAccent.copy(alpha = 0.45f), card) else Modifier.stationCardGround())
            .padding(AccountMetrics.PictureInset),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(AccountMetrics.StartGap),
    ) {
        Box(
            Modifier.size(AccountMetrics.PictureThumb).clip(RoundedCornerShape(StationMetrics.ThumbCorner))
                .background(Brush.linearGradient(listOf(Color.hsl(station.hue, 0.75f, 0.62f), Color.hsl((station.hue + 45f) % 360f, 0.60f, 0.30f)))),
        )
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
            PictureBar(station.title, 10.dp, DesignColors.InkSoft)
            PictureBar(station.creator, 8.dp, DesignColors.Outline)
            PictureBar(station.song, 8.dp, DesignColors.Outline)
        }
        val ink = if (first) YmixAccentInk else DesignColors.InkSecondary
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
            Icon(Icons.Outlined.Headphones, null, Modifier.size(StationMetrics.ChipIcon), tint = ink)
            ChipText(formatCount(station.listeners), TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Bold, color = ink, fontFeatureSettings = "tnum"))
        }
    }
}

@Composable
private fun PictureBar(width: Float, height: Dp, color: Color) {
    Box(Modifier.fillMaxWidth(width).height(height).clip(CircleShape).background(color))
}

@Composable
private fun SignInPage(context: AccountContext, onBack: () -> Unit, onSignedIn: () -> Unit, toSignUp: () -> Unit, toRecover: () -> Unit) {
    val scope = rememberCoroutineScope()
    var login by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<UiText?>(null) }

    fun submit() {
        if (login.isBlank() || password.isEmpty() || busy) return
        error = null
        scope.launch {
            context.attempt("sign-in", { busy = it }, { error = it }) {
                var captchaToken: String? = null
                repeat(3) {
                    try {
                        context.accounts.logIn(login.trim().lowercase(), password, captchaToken)
                        onSignedIn()
                        return@attempt
                    } catch (required: CaptchaRequired) {
                        captchaToken = when (val outcome = context.solveCaptcha(required.ticket)) {
                            is CaptchaOutcome.Passed -> outcome.token
                            CaptchaOutcome.Renew -> null
                            CaptchaOutcome.Cancelled -> return@attempt
                        }
                    }
                }
                error = UiText.Resource(Res.string.ymusic_account_error_not_verified)
            }
        }
    }

    val qrBeside = qrBesideSignInForm()
    val backFocus = remember { FocusRequester() }
    val form: @Composable ColumnScope.() -> Unit = {
        PageHeading(
            stringResource(if (qrBeside) Res.string.ymusic_account_sign_in_here else Res.string.ymusic_account_sign_in),
            stringResource(Res.string.ymusic_account_sign_in_subtitle),
        )
        Form(compact = qrBeside) {
            val passwordFocus = remember { FocusRequester() }
            LabeledField(
                stringResource(Res.string.ymusic_account_username_or_email),
                login,
                { login = it },
                FieldKind.USERNAME_OR_EMAIL,
                next = passwordFocus,
                autoFocus = !qrBeside,
            )
            LabeledField(stringResource(Res.string.ymusic_account_password), password, { password = it }, FieldKind.PASSWORD, focus = passwordFocus, onDone = ::submit)
            TextLink(stringResource(Res.string.ymusic_account_forgot), Modifier.align(Alignment.End), onClick = toRecover)
            ErrorLine(error)
            PillButton(stringResource(Res.string.ymusic_account_sign_in), enabled = login.isNotBlank() && password.isNotEmpty(), busy = busy, onClick = ::submit)
        }
    }

    AccountPageFrame(
        title = null,
        onBack = onBack,
        trailing = {
            OutlinedPill(
                stringResource(Res.string.ymusic_account_sign_up),
                TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = YmixAccent),
                edge = YmixAccent,
                modifier = Modifier.padding(end = DesignSpacing.Space8).height(AccountMetrics.TopBarPill),
                onClick = toSignUp,
            )
        },
        footer = if (qrBeside) null else { { ResetNote() } },
        scroll = !qrBeside,
        backFocus = backFocus.takeIf { qrBeside },
    ) {
        if (qrBeside) {
            val scrollState = rememberScrollState()
            TrackPageScroll { scrollState.canScrollBackward }
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                Row(
                    Modifier.fillMaxWidth().verticalScroll(scrollState).heightIn(min = maxHeight).padding(start = AccountMetrics.PageInset),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.weight(1f).clip(RoundedCornerShape(AccountMetrics.CardCorner)).background(DesignColors.SettingsCard)) {
                        YmusicQrSignIn(context.accounts, context.log, backFocus, onSignedIn)
                    }
                    Column(Modifier.weight(1f)) {
                        form()
                        ResetNote(Modifier.align(Alignment.CenterHorizontally))
                    }
                }
            }
        } else {
            form()
        }
    }
}

/** A TV shows the QR beside the sign-in form: the code is up at once, and no field takes the focus to pop its keyboard. */
@Composable
private fun qrBesideSignInForm(): Boolean = platformIsTelevision && LocalAccountQrHost.current != null

@Composable
private fun ResetNote(modifier: Modifier = Modifier) {
    Text(
        stringResource(Res.string.ymusic_account_reset_note),
        style = TextStyle(fontSize = 13.sp, lineHeight = 19.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
        modifier = modifier.widthIn(max = 300.dp),
    )
}

/** A solved sign-up captcha: the service lets it cover 3 sign-up calls within 10 minutes. */
private class SignUpToken(val value: String) {
    private val obtained = TimeSource.Monotonic.markNow()
    var uses = 0

    val usable: Boolean get() = uses < 3 && obtained.elapsedNow() < 9.minutes
}

/**
 * Every field is checked as it is typed, by the service's own rules (of the nickname only its length); Create account
 * waits until all of them pass. A refused nickname shows under its field until it is changed.
 */
@Composable
private fun SignUpPage(context: AccountContext, onBack: () -> Unit, toSignIn: () -> Unit, onSignedUp: (mailFailed: Boolean) -> Unit) {
    val scope = rememberCoroutineScope()
    var nickname by remember { mutableStateOf("") }
    var nicknameRefusal by remember { mutableStateOf<Pair<String, String>?>(null) }
    var username by remember { mutableStateOf("") }
    var email by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var confirm by remember { mutableStateOf("") }
    var takenName by remember { mutableStateOf<String?>(null) }
    var error by remember { mutableStateOf<UiText?>(null) }
    var busy by remember { mutableStateOf(false) }
    var token by remember { mutableStateOf<SignUpToken?>(null) }

    val shownName = YmusicAccountRules.normalizeNickname(nickname)
    val nicknameOk = YmusicAccountRules.nicknameLengthOk(nickname)
    val nicknameProblem = when {
        nicknameRefusal?.first == shownName -> nicknameRefusal?.second?.let(::refusalText)
        shownName.isNotEmpty() && !nicknameOk -> Res.string.ymusic_account_error_nickname_length
        else -> null
    }
    val name = username.trim().lowercase()
    val address = email.trim().takeIf { it.isNotEmpty() }
    val nameProblem = when {
        name == takenName -> Res.string.ymusic_account_error_username_taken
        else -> YmusicAccountRules.usernameProblem(name)?.let(::refusalText)
    }
    val passwordOk = YmusicAccountRules.passwordAcceptable(password, name.ifEmpty { null })
    val emailOk = address == null || YmusicAccountRules.normalizeEmail(address) != null
    val valid = nicknameOk && nicknameProblem == null && name.isNotEmpty() && nameProblem == null && passwordOk && confirm == password && emailOk

    fun submit() {
        if (busy || !valid) return
        error = null
        scope.launch {
            context.attempt("sign-up", { busy = it }, { failure -> error = failure }) {
                var current = token?.takeIf { it.usable }
                repeat(3) {
                    try {
                        current?.let { it.uses++ }
                        val result = context.accounts.signUp(shownName, name, password, address?.let(YmusicAccountRules::normalizeEmail), current?.value)
                        token = null
                        onSignedUp(result.emailError != null)
                        return@attempt
                    } catch (required: CaptchaRequired) {
                        current = when (val outcome = context.solveCaptcha(required.ticket)) {
                            is CaptchaOutcome.Passed -> SignUpToken(outcome.token)
                            CaptchaOutcome.Renew -> null
                            CaptchaOutcome.Cancelled -> return@attempt
                        }
                        token = current
                    } catch (refusal: YmusicAccountRefusal) {
                        when {
                            refusal.reason == "username_taken" -> takenName = name
                            refusal.reason.startsWith(NICKNAME_REFUSAL) && refusalText(refusal.reason) != null -> nicknameRefusal = shownName to refusal.reason
                            else -> throw refusal
                        }
                        return@attempt
                    }
                }
                error = UiText.Resource(Res.string.ymusic_account_error_not_verified)
            }
        }
    }

    AccountPageFrame(title = null, onBack = onBack, footer = { TextLink(stringResource(Res.string.ymusic_account_to_sign_in), onClick = toSignIn) }) {
        PageHeading(stringResource(Res.string.ymusic_account_sign_up), stringResource(Res.string.ymusic_account_sign_up_subtitle))
        Form {
            val usernameFocus = remember { FocusRequester() }
            val passwordFocus = remember { FocusRequester() }
            val confirmFocus = remember { FocusRequester() }
            val emailFocus = remember { FocusRequester() }
            LabeledField(
                stringResource(Res.string.ymusic_account_nickname),
                nickname,
                { nickname = it },
                FieldKind.NICKNAME,
                hint = stringResource(Res.string.ymusic_account_nickname_hint),
                error = nicknameProblem?.let { UiText.Resource(it) },
                next = usernameFocus,
                autoFocus = true,
            )
            // Compose tells a password manager the fields last to first, but what has a content data type at once: this puts
            // the username ahead of the email, the first of which Bitwarden saves as the login.
            Box(Modifier.semantics { contentDataType = ContentDataType.None }) {
                LabeledField(
                    stringResource(Res.string.ymusic_account_username),
                    username,
                    { username = it.lowercase() },
                    FieldKind.USERNAME,
                    hint = stringResource(Res.string.ymusic_account_username_hint),
                    error = nameProblem?.takeIf { name.isNotEmpty() }?.let { UiText.Resource(it) },
                    focus = usernameFocus,
                    next = passwordFocus,
                )
            }
            LabeledField(
                stringResource(Res.string.ymusic_account_password),
                password,
                { password = it },
                FieldKind.NEW_PASSWORD,
                hint = stringResource(Res.string.ymusic_account_password_hint),
                error = if (password.isNotEmpty() && !passwordOk) UiText.Resource(Res.string.ymusic_account_error_weak_password) else null,
                focus = passwordFocus,
                next = confirmFocus,
            )
            LabeledField(
                stringResource(Res.string.ymusic_account_confirm_password),
                confirm,
                { confirm = it },
                FieldKind.NEW_PASSWORD,
                error = if (confirm.isNotEmpty() && confirm != password) UiText.Resource(Res.string.ymusic_account_error_password_mismatch) else null,
                focus = confirmFocus,
                next = emailFocus,
            )
            LabeledField(
                stringResource(Res.string.ymusic_account_email_optional),
                email,
                { email = it },
                FieldKind.EMAIL,
                hint = stringResource(Res.string.ymusic_account_email_hint),
                error = if (emailOk) null else UiText.Resource(Res.string.ymusic_account_error_invalid_email),
                focus = emailFocus,
                onDone = ::submit,
            )
            ErrorLine(error)
            PillButton(stringResource(Res.string.ymusic_account_sign_up), enabled = valid, busy = busy, onClick = ::submit)
        }
    }
}

@Composable
private fun RecoverPage(context: AccountContext, onBack: () -> Unit, onRecovered: () -> Unit) {
    val scope = rememberCoroutineScope()
    var login by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var sent by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<UiText?>(null) }
    val canSend = login.isNotBlank()
    val canSet = code.length == CODE_LENGTH && password.isNotEmpty()

    fun send() {
        if (!canSend || busy) return
        error = null
        scope.launch {
            context.attempt("recovery request", { busy = it }, { error = it }) {
                context.accounts.recover(login.trim().lowercase())
                sent = true
            }
        }
    }

    fun setPassword() {
        if (!canSet || busy) return
        error = null
        if (!YmusicAccountRules.passwordAcceptable(password, YmusicAccountRules.loginUsername(login))) {
            error = UiText.Resource(Res.string.ymusic_account_error_weak_password)
            return
        }
        scope.launch {
            context.attempt("recovery", { busy = it }, { error = it }) {
                context.accounts.recoverConfirm(login.trim().lowercase(), code, password)
                onRecovered()
            }
        }
    }

    AccountPageFrame(title = null, onBack = onBack) {
        PageHeading(
            stringResource(Res.string.ymusic_account_forgot),
            stringResource(if (sent) Res.string.ymusic_account_recover_code_sent else Res.string.ymusic_account_recover_intro),
        )
        Form {
            if (!sent) {
                LabeledField(
                    stringResource(Res.string.ymusic_account_username_or_email),
                    login,
                    { login = it },
                    FieldKind.USERNAME_OR_EMAIL,
                    onDone = ::send,
                    autoFocus = true,
                )
                ErrorLine(error)
                PillButton(stringResource(Res.string.ymusic_account_send_code), enabled = canSend, busy = busy, onClick = ::send)
                return@Form
            }
            val passwordFocus = remember { FocusRequester() }
            CodeBoxes(code, next = passwordFocus) { code = it }
            LabeledField(
                stringResource(Res.string.ymusic_account_new_password),
                password,
                { password = it },
                FieldKind.NEW_PASSWORD,
                hint = stringResource(Res.string.ymusic_account_password_hint),
                focus = passwordFocus,
                onDone = ::setPassword,
            )
            ErrorLine(error)
            PillButton(stringResource(Res.string.ymusic_account_set_password), enabled = canSet, busy = busy, onClick = ::setPassword)
        }
    }
}

@Composable
private fun AccountOverview(
    context: AccountContext,
    account: YmusicAccount,
    ymix: AccountYmix?,
    purchases: YmixPurchases?,
    notice: UiText?,
    onBack: () -> Unit,
    toBindEmail: () -> Unit,
    toChangePassword: () -> Unit,
    toDelete: () -> Unit,
    toTicketHistory: () -> Unit,
    toPurchases: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val me = ymix?.me
    var editingNickname by remember { mutableStateOf(false) }
    var resetPrompted by remember { mutableStateOf(false) }
    LaunchedEffect(context.accounts) {
        try {
            context.accounts.refresh()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            context.log?.log(Logger.Level.WARN, "ymusic account: re-reading the account failed", e)
        }
    }
    LaunchedEffect(account.nicknameReset) {
        if (account.nicknameReset && !resetPrompted) {
            resetPrompted = true
            editingNickname = true
        }
    }
    AccountPageFrame(
        title = stringResource(Res.string.ymusic_account_title),
        onBack = onBack,
    ) {
        AccountHeader(account, me) { editingNickname = true }
        if (purchases != null) MonthlyCoffeeThanks(purchases, account)
        notice?.let {
            Text(it.resolve(), style = TextStyle(fontSize = 13.sp, color = DesignColors.Ink), modifier = Modifier.padding(horizontal = AccountMetrics.RowInset, vertical = DesignSpacing.Space4))
        }

        LocalRemoteControl.current?.let { RemoteControlRows(it) }

        val onClaimPremium = ymix?.onClaimPremium
        if (onClaimPremium != null) {
            AccountRow(Icons.Outlined.CardGiftcard, stringResource(Res.string.ymix_claim_title), chevron = true, onClick = onClaimPremium)
        } else if (ymix != null && me != null && !me.premium) {
            PremiumLine()
        }
        if (ymix != null && me != null) {
            SectionLabel(stringResource(Res.string.ymusic_account_section_tickets))
            TicketsRow(me, ymix)
            if (ymix.store != null) {
                AccountRow(
                    Icons.Outlined.History,
                    stringResource(Res.string.ymix_history_tickets),
                    chevron = true,
                    onClick = toTicketHistory,
                )
                AccountRow(
                    Icons.AutoMirrored.Outlined.ReceiptLong,
                    stringResource(Res.string.ymix_history_purchases),
                    subtitle = stringResource(Res.string.ymix_history_purchases_sub),
                    chevron = true,
                    onClick = toPurchases,
                )
            }
        }

        SectionLabel(stringResource(Res.string.ymusic_account_section_sign_in))
        val pending = account.pendingEmail
        val email = account.email
        AccountRow(
            Icons.Outlined.MailOutline,
            stringResource(Res.string.ymusic_account_recovery_email),
            subtitle = when {
                pending != null -> stringResource(Res.string.ymusic_account_email_pending, pending)
                email != null -> stringResource(Res.string.ymusic_account_email_verified, email)
                else -> stringResource(Res.string.ymusic_account_email_warning)
            },
            subtitleWarning = pending == null && email == null,
            chevron = true,
            onClick = toBindEmail,
        )
        AccountRow(Icons.Outlined.Lock, stringResource(Res.string.ymusic_account_change_password), chevron = true, onClick = toChangePassword)
        AccountRow(Icons.AutoMirrored.Outlined.Logout, stringResource(Res.string.ymusic_account_sign_out)) { scope.launch { context.accounts.logOut() } }
        Text(
            stringResource(Res.string.ymusic_account_delete),
            style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Medium, color = MaterialTheme.colorScheme.error),
            modifier = Modifier.align(Alignment.CenterHorizontally).padding(top = AccountMetrics.DeleteGap, bottom = DesignSpacing.Space24)
                .focusClip(RoundedCornerShape(6.dp)).clickable(role = Role.Button, onClick = toDelete)
                .padding(horizontal = DesignSpacing.Space8, vertical = DesignSpacing.Space4),
        )
    }
    if (editingNickname) NicknameDialog(context, account) { editingNickname = false }
}

@Composable
private fun RemoteControlRows(panel: RemoteControlPanel) {
    val scope = rememberCoroutineScope()
    val allowed by remember(panel) { panel.settings.flow(AppSettings.remoteControlAllowed) }.collectAsStateWithLifecycle()
    val controllers by panel.controllers.collectAsStateWithLifecycle()
    Row(
        Modifier.fillMaxWidth().heightIn(min = AccountMetrics.RowHeight)
            .toggleable(value = allowed, role = Role.Switch) { scope.launch { panel.settings.put(AppSettings.remoteControlAllowed, it) } }
            .padding(horizontal = AccountMetrics.RowInset, vertical = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
    ) {
        Icon(Icons.Outlined.Devices, null, Modifier.size(AccountMetrics.RowIcon), tint = DesignColors.InkMuted)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
            Text(stringResource(Res.string.remote_control_allow), style = TextStyle(fontSize = 15.sp, color = DesignColors.Ink))
            val hint = if (platformIsTelevision) Res.string.remote_control_allow_hint_tv else Res.string.remote_control_allow_hint
            Text(stringResource(hint), style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = DesignColors.InkSoft))
        }
        CompactSwitch(allowed)
    }
    val names = controllers.mapNotNull { it.name }.distinct()
    if (allowed && names.isNotEmpty()) {
        AccountRow(
            Icons.Outlined.Smartphone,
            stringResource(Res.string.remote_control_by, names.joinToString()),
            color = DesignColors.Accent,
            onClick = null,
        )
    }
}

/** The phone's monthly coffee, only while it was bought for [account]: the thanks, and Google Play's page of it. */
@Composable
private fun MonthlyCoffeeThanks(purchases: YmixPurchases, account: YmusicAccount) {
    LaunchedEffect(purchases) { purchases.refreshMonthly() }
    val plan = purchases.monthly.collectAsStateWithLifecycle().value ?: return
    if (plan.purchase.obfuscatedAccountId != YmixStore.obfuscatedAccountId(account.id)) return
    val colors = rememberCoffeeColors()
    val uriHandler = LocalUriHandler.current
    Row(
        Modifier.padding(horizontal = AccountMetrics.RowInset).fillMaxWidth().clip(RoundedCornerShape(AccountMetrics.CoffeeCorner))
            .background(colors.chosen)
            .padding(start = DesignSpacing.Space16, end = DesignSpacing.Space16, top = DesignSpacing.Space8 + DesignSpacing.Space4, bottom = DesignSpacing.Space4),
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4),
    ) {
        Box(Modifier.size(AccountMetrics.CoffeePlate).clip(CircleShape).background(colors.plate), contentAlignment = Alignment.Center) {
            Icon(Icons.Outlined.LocalCafe, null, Modifier.size(AccountMetrics.HistoryArtIcon), tint = colors.line)
        }
        Column(Modifier.weight(1f)) {
            Text(
                pluralStringResource(Res.plurals.ymix_coffee_thanks_monthly, plan.coffees, plan.coffees),
                style = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkStrong),
                modifier = Modifier.padding(top = DesignSpacing.Space8),
            )
            ManageInPlayLink(colors.ink) { uriHandler.openUri(purchases.subscriptionPage(plan.productId)) }
        }
    }
}

/** "Manage in Google Play" as a link to Play's page of a monthly coffee. */
@Composable
private fun ManageInPlayLink(ink: Color, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Row(
        modifier.heightIn(min = AccountMetrics.ManageHeight).bleed(DesignSpacing.Space8, 0.dp).focusClip(RoundedCornerShape(6.dp))
            .clickable(role = Role.Button, onClick = onClick).padding(horizontal = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2),
    ) {
        Text(stringResource(Res.string.ymix_coffee_manage), style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = ink), maxLines = 1)
        Icon(Icons.AutoMirrored.Outlined.OpenInNew, null, Modifier.size(AccountMetrics.ManageIcon), tint = ink)
    }
}

/** The nickname and its pencil, then the private `@username` and the donor badge (PB-account). No Premium tag here. */
@Composable
private fun AccountHeader(account: YmusicAccount, me: YmixMe?, onEditNickname: () -> Unit) {
    val badge = me?.badge
    Row(
        Modifier.fillMaxWidth().padding(start = AccountMetrics.RowInset, end = AccountMetrics.RowInset, top = DesignSpacing.Space4, bottom = DesignSpacing.Space16),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16 - DesignSpacing.Space2),
    ) {
        Box(
            Modifier.size(AccountMetrics.Avatar).clip(CircleShape).background(badge?.let { badgeColors(it).ink } ?: YmixAccent),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                account.nickname.firstCodePoint()?.uppercase().orEmpty(),
                style = TextStyle(fontSize = 24.sp, fontWeight = FontWeight.ExtraBold, color = if (badge != null) DesignColors.Surface else OnYmixAccent),
            )
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
                Text(
                    account.nickname,
                    style = TextStyle(fontSize = 20.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false).semantics { heading() },
                )
                ActionIcon(
                    Icons.Outlined.Edit,
                    stringResource(Res.string.ymusic_account_edit_nickname),
                    // The tap area adds no height, which would push the name off the avatar's middle.
                    Modifier.height(AccountMetrics.NicknameEditIcon).wrapContentHeight(unbounded = true),
                    iconSize = AccountMetrics.NicknameEditIcon,
                    hitSize = AccountMetrics.NicknameEditHit,
                    tint = DesignColors.InkMuted,
                    onClick = onEditNickname,
                )
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
                Text(
                    "@" + account.username,
                    style = TextStyle(fontSize = 13.sp, color = DesignColors.InkMuted),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                badge?.let { BadgeChip(it, large = true) }
            }
        }
    }
}

/** For an account that hasn't bought anything (PB-account-free): what makes it Premium, and that it opens the chat. */
@Composable
private fun PremiumLine() {
    val shape = RoundedCornerShape(AccountMetrics.CardCorner + DesignSpacing.Space2)
    val premium = stringResource(Res.string.ymix_premium)
    val line = stringResource(Res.string.ymix_premium_pitch, premium)
    Row(
        Modifier.fillMaxWidth().padding(horizontal = AccountMetrics.RowInset, vertical = DesignSpacing.Space4)
            .clip(shape).background(DesignColors.SettingsCard).border(1.dp, DesignColors.Divider, shape)
            .padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space16 - DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4),
    ) {
        Box(Modifier.size(AccountMetrics.PremiumPlate).clip(CircleShape).background(YmixAccentSoft), contentAlignment = Alignment.Center) {
            Icon(Icons.AutoMirrored.Outlined.Chat, null, Modifier.size(AccountMetrics.PremiumIcon), tint = YmixAccent)
        }
        Text(
            boldPart(line, premium, SpanStyle(fontWeight = FontWeight.Bold, color = DesignColors.InkStrong)),
            style = TextStyle(fontSize = 13.sp, lineHeight = 19.sp, color = DesignColors.InkSecondary),
        )
    }
}

/**
 * Edit nickname (PB-nickname-edit): the field with its length as a reader counts it, the service's refusal under it,
 * and while the 7 days since the last change run, the date it may change again with Save off. After a moderator reset
 * ([YmusicAccount.nicknameReset]) it says so, opens empty and has no wait.
 */
@Composable
private fun NicknameDialog(context: AccountContext, account: YmusicAccount, onDismiss: () -> Unit) {
    val scope = rememberCoroutineScope()
    var nickname by remember { mutableStateOf(if (account.nicknameReset) "" else account.nickname) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<UiText?>(null) }
    var refusedName by remember { mutableStateOf<String?>(null) }
    var changeableAt by remember { mutableStateOf(account.nicknameChangeableAt) }
    val now = remember { Clock.System.now().toEpochMilliseconds() }
    val waitUntil = changeableAt?.takeIf { !account.nicknameReset && it > now }
    val normalized = YmusicAccountRules.normalizeNickname(nickname)
    val length = YmusicAccountRules.nicknameLength(nickname)
    val lengthOk = YmusicAccountRules.nicknameLengthOk(nickname)
    val shownError = when {
        waitUntil != null -> UiText.Resource(Res.string.ymusic_account_nickname_next, formatShortDate(waitUntil))
        error != null && refusedName == normalized -> error
        normalized.isNotEmpty() && !lengthOk -> UiText.Resource(Res.string.ymusic_account_error_nickname_length)
        else -> null
    }
    val canSave = waitUntil == null && lengthOk && !busy && shownError == null

    fun save() {
        if (!canSave) return
        if (normalized == account.nickname && !account.nicknameReset) {
            onDismiss()
            return
        }
        error = null
        scope.launch {
            context.attempt("changing the nickname", { busy = it }, { failure ->
                refusedName = normalized
                error = failure
            }) {
                try {
                    context.accounts.setNickname(normalized)
                    onDismiss()
                } catch (refusal: YmusicAccountRefusal) {
                    val nextAt = refusal.nextAt
                    if (refusal.reason == "nickname_too_soon" && nextAt != null) changeableAt = nextAt else throw refusal
                }
            }
        }
    }

    ElevatedBarDialog(
        title = stringResource(Res.string.ymusic_account_nickname),
        onDismiss = onDismiss,
        canScrollBackward = false,
        canScrollForward = false,
        maxWidth = AccountMetrics.NicknameDialogWidth,
        dismissOnClickOutside = false,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss)
            TextButton(onClick = ::save, enabled = canSave) {
                Text(stringResource(Res.string.dialog_save), color = if (canSave) YmixAccent else DesignColors.InkSoft)
            }
        },
    ) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space16),
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16 - DesignSpacing.Space4),
        ) {
            if (account.nicknameReset) {
                Text(stringResource(Res.string.ymusic_account_nickname_reset), style = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, color = DesignColors.Ink))
            }
            LabeledField(
                stringResource(Res.string.ymusic_account_nickname),
                nickname,
                { nickname = it },
                FieldKind.NICKNAME,
                hint = stringResource(Res.string.ymusic_account_nickname_edit_hint),
                error = shownError,
                onDone = ::save,
                autoFocus = true,
                counter = "$length/${YmusicAccountRules.NICKNAME_MAX}",
                labelShown = false,
            )
        }
    }
}

private const val NICKNAME_REFUSAL = "nickname_"

@Composable
private fun SectionLabel(text: String) {
    Text(
        text.uppercase(),
        style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Bold, letterSpacing = 0.7.sp, color = DesignColors.InkSecondary),
        modifier = Modifier.padding(start = AccountMetrics.RowInset, end = AccountMetrics.RowInset, top = AccountMetrics.FormGap, bottom = DesignSpacing.Space8)
            .semantics { heading() },
    )
}

@Composable
private fun TicketsRow(me: YmixMe, ymix: AccountYmix) {
    AccountRow(
        Icons.Outlined.ConfirmationNumber,
        pluralStringResource(Res.plurals.ymix_ticket_count, me.paidTickets, formatCount(me.paidTickets)),
        iconTint = YmixAccent,
        trailing = ymix.onGetMore?.let { { Text(stringResource(Res.string.ymix_store_get_more), style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium, color = YmixAccent)) } },
        onClick = ymix.onGetMore,
    )
}

@Composable
private fun AccountRow(
    icon: ImageVector,
    title: String,
    subtitle: String? = null,
    subtitleWarning: Boolean = false,
    color: Color = DesignColors.Ink,
    iconTint: Color = if (color == DesignColors.Ink) DesignColors.InkMuted else color,
    chevron: Boolean = false,
    trailing: (@Composable () -> Unit)? = null,
    onClick: (() -> Unit)?,
) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = AccountMetrics.RowHeight)
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(horizontal = AccountMetrics.RowInset, vertical = DesignSpacing.Space8),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
    ) {
        Icon(icon, null, Modifier.size(AccountMetrics.RowIcon), tint = iconTint)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
                Text(title, style = TextStyle(fontSize = 15.sp, color = color))
                if (subtitleWarning) Icon(Icons.Outlined.WarningAmber, null, Modifier.size(16.dp), tint = WarnInk)
            }
            subtitle?.let {
                Text(it, style = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = if (subtitleWarning) WarnInk else DesignColors.InkSoft))
            }
        }
        trailing?.invoke()
        if (chevron) Icon(Icons.AutoMirrored.Outlined.KeyboardArrowRight, null, Modifier.size(18.dp), tint = DesignColors.InkSoft)
    }
}

@Composable
private fun BindEmailPage(context: AccountContext, account: YmusicAccount, onBack: () -> Unit, onBound: () -> Unit) {
    val scope = rememberCoroutineScope()
    var email by remember { mutableStateOf(account.pendingEmail ?: account.email ?: "") }
    var code by remember { mutableStateOf("") }
    var askCode by remember { mutableStateOf(account.pendingEmail != null) }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<UiText?>(null) }
    var sentAt by remember { mutableLongStateOf(if (account.pendingEmail != null) 0L else Long.MIN_VALUE) }

    fun send(address: String) {
        error = null
        scope.launch {
            context.attempt("binding an email", { busy = it }, { error = it }) {
                context.accounts.bindEmail(address)
                sentAt = monotonicMs()
                askCode = true
            }
        }
    }

    fun sendTyped() {
        if (email.isBlank() || busy) return
        val address = YmusicAccountRules.normalizeEmail(email)
        if (address == null) error = UiText.Resource(Res.string.ymusic_account_error_invalid_email) else send(address)
    }

    fun verify() {
        if (code.length != CODE_LENGTH || busy) return
        error = null
        scope.launch {
            context.attempt("verifying an email", { busy = it }, { error = it }) {
                context.accounts.verifyEmail(code)
                onBound()
            }
        }
    }

    AccountPageFrame(title = stringResource(Res.string.ymusic_account_recovery_email), onBack = onBack) {
        Row(
            Modifier.fillMaxWidth().padding(start = AccountMetrics.PageInset, end = AccountMetrics.PageInset, top = DesignSpacing.Space4),
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
        ) {
            Box(Modifier.weight(1f).height(AccountMetrics.StepHeight).clip(RoundedCornerShape(2.dp)).background(YmixAccent))
            Box(Modifier.weight(1f).height(AccountMetrics.StepHeight).clip(RoundedCornerShape(2.dp)).background(if (askCode) YmixAccent else DesignColors.Divider))
        }
        Spacer(Modifier.height(DesignSpacing.Space16))
        if (!askCode) {
            PageHeading(stringResource(Res.string.ymusic_account_add_email), stringResource(Res.string.ymusic_account_email_hint))
            Form {
                LabeledField(stringResource(Res.string.ymusic_account_email), email, { email = it }, FieldKind.EMAIL, onDone = ::sendTyped, autoFocus = true)
                ErrorLine(error)
                PillButton(stringResource(Res.string.ymusic_account_send_code), enabled = email.isNotBlank(), busy = busy, onClick = ::sendTyped)
            }
            return@AccountPageFrame
        }
        PageHeading(stringResource(Res.string.ymusic_account_enter_code), stringResource(Res.string.ymusic_account_code_sent, email))
        Form {
            CodeBoxes(code, onDone = ::verify) { code = it }
            ErrorLine(error)
            PillButton(stringResource(Res.string.ymusic_account_verify), enabled = code.length == CODE_LENGTH, busy = busy, onClick = ::verify)
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                TextLink(stringResource(Res.string.ymusic_account_change_email)) {
                    code = ""
                    error = null
                    askCode = false
                }
                Spacer(Modifier.weight(1f))
                ResendLink(sentAt, enabled = !busy) { YmusicAccountRules.normalizeEmail(email)?.let(::send) }
            }
        }
    }
}

/** "Resend in 0:42" until [RESEND_AFTER_MS] after [sentAt] (monotonic ms), then a link that sends the code again. */
@Composable
private fun ResendLink(sentAt: Long, enabled: Boolean, onResend: () -> Unit) {
    var now by remember { mutableLongStateOf(monotonicMs()) }
    val left = if (sentAt == Long.MIN_VALUE) 0L else (sentAt + RESEND_AFTER_MS - now).coerceAtLeast(0)
    LaunchedEffect(sentAt, left > 0) {
        while (sentAt != Long.MIN_VALUE && sentAt + RESEND_AFTER_MS > now) {
            delay(RESEND_TICK_MS)
            now = monotonicMs()
        }
    }
    if (left > 0) {
        Text(
            stringResource(Res.string.ymusic_account_resend_in, clockLabel(left)),
            style = TextStyle(fontSize = 14.sp, color = DesignColors.InkSoft, fontFeatureSettings = "tnum"),
            modifier = Modifier.padding(vertical = DesignSpacing.Space8),
        )
    } else {
        TextLink(stringResource(Res.string.ymusic_account_resend_code), enabled = enabled, onClick = onResend)
    }
}

private val ResendClock = TimeSource.Monotonic.markNow()

private fun monotonicMs(): Long = ResendClock.elapsedNow().inWholeMilliseconds

private const val RESEND_AFTER_MS = 60_000L
private const val RESEND_TICK_MS = 1_000L
private const val CODE_LENGTH = 6

@Composable
private fun ChangePasswordPage(context: AccountContext, account: YmusicAccount, onBack: () -> Unit, onChanged: () -> Unit) {
    val scope = rememberCoroutineScope()
    var current by remember { mutableStateOf("") }
    var next by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<UiText?>(null) }
    val canSubmit = current.isNotEmpty() && next.isNotEmpty()

    fun submit() {
        if (!canSubmit || busy) return
        if (!YmusicAccountRules.passwordAcceptable(next, account.username)) {
            error = UiText.Resource(Res.string.ymusic_account_error_weak_password)
            return
        }
        error = null
        scope.launch {
            context.attempt("changing the password", { busy = it }, { error = it }) {
                context.accounts.changePassword(current, next)
                onChanged()
            }
        }
    }

    AccountPageFrame(title = stringResource(Res.string.ymusic_account_change_password), onBack = onBack) {
        Form {
            val nextFocus = remember { FocusRequester() }
            LabeledField(
                stringResource(Res.string.ymusic_account_current_password),
                current,
                { current = it },
                FieldKind.PASSWORD,
                next = nextFocus,
                autoFocus = true,
            )
            LabeledField(
                stringResource(Res.string.ymusic_account_new_password),
                next,
                { next = it },
                FieldKind.NEW_PASSWORD,
                hint = stringResource(Res.string.ymusic_account_password_hint),
                focus = nextFocus,
                onDone = ::submit,
            )
            ErrorLine(error)
            PillButton(stringResource(Res.string.ymusic_account_change_password), enabled = canSubmit, busy = busy, onClick = ::submit)
        }
    }
}

@Composable
private fun DeletePage(context: AccountContext, onBack: () -> Unit, onDeleted: () -> Unit) {
    val scope = rememberCoroutineScope()
    var password by remember { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<UiText?>(null) }

    AccountPageFrame(title = stringResource(Res.string.ymusic_account_delete), onBack = onBack) {
        Form {
            Text(stringResource(Res.string.ymusic_account_delete_confirm), style = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, color = DesignColors.Ink))
            LabeledField(stringResource(Res.string.ymusic_account_password), password, { password = it }, FieldKind.PASSWORD, autoFocus = true)
            ErrorLine(error)
            PillButton(stringResource(Res.string.ymusic_account_delete), enabled = password.isNotEmpty(), busy = busy, destructive = true) {
                error = null
                scope.launch {
                    context.attempt("deleting the account", { busy = it }, { error = it }) {
                        context.accounts.delete(password)
                        onDeleted()
                    }
                }
            }
        }
    }
}

/** The 6-digit code as six boxes over one hidden field; the box the next digit goes in is outlined. */
@Composable
private fun CodeBoxes(code: String, next: FocusRequester? = null, onDone: (() -> Unit)? = null, onChange: (String) -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    val label = stringResource(Res.string.ymusic_account_code)
    BasicTextField(
        value = code,
        onValueChange = { typed -> onChange(typed.filter { it in '0'..'9' }.take(CODE_LENGTH)) },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword, imeAction = fieldAction(next)),
        keyboardActions = fieldActions(next, onDone),
        cursorBrush = SolidColor(Color.Transparent),
        modifier = Modifier.fillMaxWidth().focusRequester(focus).semantics { contentDescription = label },
        decorationBox = {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                repeat(CODE_LENGTH) { index ->
                    val shape = RoundedCornerShape(AccountMetrics.FieldCorner)
                    val next = index == code.length
                    Box(
                        Modifier.size(AccountMetrics.CodeBoxWidth, AccountMetrics.CodeBoxHeight).clip(shape)
                            .border(if (next) 2.dp else 1.dp, if (next) YmixAccent else DesignColors.OutlineSoft, shape),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(code.getOrNull(index)?.toString().orEmpty(), style = TextStyle(fontSize = 24.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong))
                    }
                }
            }
        },
    )
}

/** An account history read a page at a time with [fetch]; [loadMore] asks for the next one. */
@Stable
private class HistoryPager<T>(
    private val scope: CoroutineScope,
    private val log: Logger?,
    private val what: String,
    private val fetch: suspend (before: String?) -> YmixPage<T>,
) {
    val items = mutableStateListOf<T>()
    var loading by mutableStateOf(false)
        private set
    var error by mutableStateOf<UiText?>(null)
        private set
    var done by mutableStateOf(false)
        private set
    private var next: String? = null

    fun loadMore() {
        if (loading || done) return
        loading = true
        error = null
        scope.launch {
            try {
                val page = fetch(next)
                items += page.items
                next = page.next
                done = page.next == null
            } catch (e: CancellationException) {
                throw e
            } catch (e: YmixRefusal) {
                error = ymixErrorText(e)
            } catch (e: Exception) {
                log?.captureUnlessEnvironmental(e, "ymix: loading the $what failed")
                error = ymixErrorText(e)
            } finally {
                loading = false
            }
        }
    }
}

@Composable
private fun <T> rememberHistoryPager(log: Logger?, what: String, fetch: suspend (before: String?) -> YmixPage<T>): HistoryPager<T> {
    val scope = rememberCoroutineScope()
    val pager = remember(scope) { HistoryPager(scope, log, what, fetch) }
    LaunchedEffect(pager) { pager.loadMore() }
    return pager
}

/** [pager]'s rows as a list that asks for the next page near its end, with the empty, failed and loading states. */
@Composable
private fun <T> HistoryList(pager: HistoryPager<T>, rows: LazyListScope.(List<T>) -> Unit) {
    val list = rememberLazyListState()
    TrackPageScroll { list.canScrollBackward }
    LaunchedEffect(list, pager) {
        snapshotFlow { list.layoutInfo.let { (it.visibleItemsInfo.lastOrNull()?.index ?: 0) >= it.totalItemsCount - HISTORY_PREFETCH } }
            .collect { near -> if (near) pager.loadMore() }
    }
    LazyColumn(Modifier.fillMaxSize(), state = list) {
        rows(pager.items)
        when {
            pager.error != null -> item(key = "history-error") {
                Column(Modifier.fillParentMaxWidth().padding(DesignSpacing.Space24), horizontalAlignment = Alignment.CenterHorizontally) {
                    Text(pager.error?.resolve().orEmpty(), style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted, textAlign = TextAlign.Center))
                    TextLink(stringResource(Res.string.retry), onClick = pager::loadMore)
                }
            }
            pager.loading -> item(key = "history-loading") {
                Box(Modifier.fillParentMaxWidth().padding(DesignSpacing.Space24), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(Modifier.size(28.dp), color = YmixAccent, strokeWidth = 2.5.dp)
                }
            }
            pager.done && pager.items.isEmpty() -> item(key = "history-empty") {
                Text(
                    stringResource(Res.string.ymix_history_empty),
                    style = TextStyle(fontSize = 14.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
                    modifier = Modifier.fillParentMaxWidth().padding(DesignSpacing.Space24),
                )
            }
        }
    }
}

private const val HISTORY_PREFETCH = 5

@Composable
private fun TicketHistoryPage(ymix: AccountYmix, store: YmixStore, log: Logger?, onBack: () -> Unit) {
    val pager = rememberHistoryPager(log, "ticket history") { before -> store.ticketHistory(before) }
    AccountPageFrame(title = stringResource(Res.string.ymix_history_tickets), onBack = onBack, scroll = false) {
        ymix.me?.let { TicketsRow(it, ymix.copy(onGetMore = null)) }
        HistoryList(pager) { entries ->
            var day: LocalDate? = null
            entries.forEachIndexed { index, entry ->
                val date = localDate(entry.at)
                if (date != day) {
                    day = date
                    item(key = "day:$date") { DayHeader(date, entry.at) }
                }
                item(key = "t:$index") { TicketEntryRow(entry) }
            }
        }
    }
}

private fun AccountYmix.copy(onGetMore: (() -> Unit)?): AccountYmix = AccountYmix(me, onGetMore, store, onClaimPremium)

private fun localDate(epochMs: Long): LocalDate = Instant.fromEpochMilliseconds(epochMs).toLocalDateTime(TimeZone.currentSystemDefault()).date

@Composable
private fun DayHeader(date: LocalDate, epochMs: Long) {
    val today = localDate(Clock.System.now().toEpochMilliseconds())
    val label = when (date) {
        today -> stringResource(Res.string.ymix_history_today)
        today.minus(1, DateTimeUnit.DAY) -> stringResource(Res.string.ymix_history_yesterday)
        else -> formatShortDate(epochMs)
    }
    SectionLabel(label)
}

@Composable
private fun TicketEntryRow(entry: YmixTicketEntry) {
    val time = formatTimeOfDay(entry.at)
    val green = YmixAccent
    val title: String
    val meta: String
    when (entry.kind) {
        YmixTicketEntry.Kind.PURCHASE -> {
            title = pluralStringResource(Res.plurals.ymix_ticket_count, entry.delta ?: 0, formatCount(entry.delta ?: 0))
            meta = stringResource(Res.string.ymix_history_bought, time)
        }
        YmixTicketEntry.Kind.REFUND -> {
            title = stringResource(Res.string.ymix_history_refund_purchase)
            meta = time
        }
        YmixTicketEntry.Kind.ADMIN -> {
            title = stringResource(Res.string.ymix_history_gift)
            meta = time
        }
        YmixTicketEntry.Kind.STATION -> {
            title = entry.title ?: stringResource(Res.string.ymix_new_station)
            meta = stringResource(Res.string.ymix_history_station, time)
        }
    }
    Row(
        Modifier.fillMaxWidth().heightIn(min = AccountMetrics.RowHeight).padding(horizontal = AccountMetrics.RowInset, vertical = DesignSpacing.Space4),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4),
    ) {
        val plate = RoundedCornerShape(8.dp)
        Box(Modifier.size(AccountMetrics.HistoryArt).clip(plate).background(DesignColors.SettingsCard), contentAlignment = Alignment.Center) {
            val icon = when (entry.kind) {
                YmixTicketEntry.Kind.PURCHASE -> Icons.Outlined.ConfirmationNumber
                YmixTicketEntry.Kind.REFUND -> Icons.AutoMirrored.Outlined.Undo
                YmixTicketEntry.Kind.ADMIN -> Icons.Outlined.CardGiftcard
                YmixTicketEntry.Kind.STATION -> Icons.Outlined.Sensors
            }
            Icon(icon, null, Modifier.size(20.dp), tint = if (entry.kind == YmixTicketEntry.Kind.PURCHASE) green else DesignColors.InkMuted)
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkStrong), maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(meta, style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        val delta = entry.delta ?: 0
        Text(
            if (delta > 0) "+$delta" else "−${-delta}",
            style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = if (delta > 0) green else DesignColors.InkStrong, fontFeatureSettings = "tnum"),
            modifier = Modifier.widthIn(min = AccountMetrics.HistoryAmount),
            textAlign = TextAlign.End,
        )
    }
}

/** [purchases] (Android): an active monthly coffee's row leads to its page in Google Play. */
@Composable
private fun PurchasesPage(store: YmixStore, purchases: YmixPurchases?, log: Logger?, onBack: () -> Unit) {
    val pager = rememberHistoryPager(log, "purchases") { before -> store.purchases(before) }
    val manageInk = rememberCoffeeColors().ink
    val uriHandler = LocalUriHandler.current
    AccountPageFrame(
        title = stringResource(Res.string.ymix_history_purchases),
        onBack = onBack,
        scroll = false,
        footer = {
            Text(
                stringResource(Res.string.ymix_purchases_note),
                style = TextStyle(fontSize = 13.sp, lineHeight = 19.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
            )
        },
    ) {
        HistoryList(pager) { entries ->
            entries.forEachIndexed { index, entry ->
                val monthlyCoffee = entry.state == YmixPurchaseEntry.State.ACTIVE && entry.kind == YmixProductKind.SUBSCRIPTION &&
                    entry.group == YmixProductGroup.COFFEE
                val manage: (() -> Unit)? = purchases?.takeIf { monthlyCoffee }?.let { play -> { uriHandler.openUri(play.subscriptionPage(entry.productId)) } }
                item(key = "p:$index") { PurchaseRow(entry, manage, manageInk) }
            }
        }
    }
}

/** "3 coffees", "3 coffees a month" or "50 tickets". */
@Composable
private fun purchaseTitle(entry: YmixPurchaseEntry): String {
    val coffees = coffeeCount(entry.productId)
    return when {
        entry.group == YmixProductGroup.COFFEE && coffees != null && entry.kind == YmixProductKind.SUBSCRIPTION ->
            pluralStringResource(Res.plurals.ymix_coffee_monthly_count, coffees, coffees)
        entry.group == YmixProductGroup.COFFEE && coffees != null -> pluralStringResource(Res.plurals.ymix_coffee_count, coffees, coffees)
        else -> pluralStringResource(Res.plurals.ymix_ticket_count, entry.tickets ?: 0, formatCount(entry.tickets ?: 0))
    }
}

/** [onManage]: the row's "Manage in Google Play" under its title, in [manageInk]. */
@Composable
private fun PurchaseRow(entry: YmixPurchaseEntry, onManage: (() -> Unit)?, manageInk: Color) {
    Column(Modifier.fillMaxWidth()) {
        PurchaseLine(entry, bottom = if (onManage == null) DesignSpacing.Space8 else 0.dp)
        if (onManage != null) {
            ManageInPlayLink(
                manageInk,
                Modifier.padding(
                    start = AccountMetrics.RowInset + AccountMetrics.HistoryArt + DesignSpacing.Space8 + DesignSpacing.Space4,
                    bottom = DesignSpacing.Space4 + DesignSpacing.Space2,
                ),
                onClick = onManage,
            )
        }
    }
}

@Composable
private fun PurchaseLine(entry: YmixPurchaseEntry, bottom: Dp) {
    val coffee = entry.group == YmixProductGroup.COFFEE
    val live = entry.state == YmixPurchaseEntry.State.CREDITED || entry.state == YmixPurchaseEntry.State.ACTIVE
    val (plate, ink) = when {
        !live -> DesignColors.SettingsCard to DesignColors.InkSoft
        coffee -> WarnSoft to WarnInk
        else -> YmixAccentSoft to YmixAccent
    }
    Row(
        Modifier.fillMaxWidth().heightIn(min = AccountMetrics.PurchaseRowHeight)
            .padding(start = AccountMetrics.RowInset, end = AccountMetrics.RowInset, top = DesignSpacing.Space8, bottom = bottom),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4),
    ) {
        Box(Modifier.size(AccountMetrics.HistoryArt).clip(CircleShape).background(plate), contentAlignment = Alignment.Center) {
            Icon(if (coffee) Icons.Outlined.LocalCafe else Icons.Outlined.ConfirmationNumber, null, Modifier.size(AccountMetrics.HistoryArtIcon), tint = ink)
        }
        Column(Modifier.weight(1f)) {
            Text(
                purchaseTitle(entry),
                style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = DesignColors.InkStrong),
            )
            Text(
                listOfNotNull(formatShortDate(entry.at), entry.orderId).joinToString(" · "),
                style = TextStyle(fontSize = 12.sp, color = DesignColors.InkSoft),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        val state = when (entry.state) {
            YmixPurchaseEntry.State.CREDITED -> stringResource(Res.string.ymix_purchase_added)
            YmixPurchaseEntry.State.ACTIVE -> if (entry.kind == YmixProductKind.SUBSCRIPTION) null else stringResource(Res.string.ymix_purchase_added)
            YmixPurchaseEntry.State.EXPIRED -> stringResource(Res.string.ymix_purchase_ended)
            YmixPurchaseEntry.State.REFUNDED -> stringResource(Res.string.ymix_purchase_refunded)
        }
        state?.let {
            Text(
                it,
                style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.Bold, color = ink),
                maxLines = 1,
                modifier = Modifier.clip(RoundedCornerShape(10.dp)).background(plate).padding(horizontal = DesignSpacing.Space8, vertical = 3.dp),
            )
        }
    }
}
