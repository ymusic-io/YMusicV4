package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.outlined.ConfirmationNumber
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.PhoneAndroid
import androidx.compose.material.icons.outlined.WarningAmber
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.PathOperation
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_back
import io.ymusic.ui.resources.cd_close
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.retry
import io.ymusic.ui.resources.ymix_buy_on_android
import io.ymusic.ui.resources.ymix_claim_not_bought
import io.ymusic.ui.resources.ymix_claim_taken
import io.ymusic.ui.resources.ymix_going_live_ticket
import io.ymusic.ui.resources.ymix_no_ticket_title
import io.ymusic.ui.resources.ymix_shop_admit
import io.ymusic.ui.resources.ymix_shop_buy
import io.ymusic.ui.resources.ymix_shop_intro
import io.ymusic.ui.resources.ymix_shop_small_print
import io.ymusic.ui.resources.ymix_shop_support_title
import io.ymusic.ui.resources.ymix_shop_you_have
import io.ymusic.ui.resources.ymix_store_app_body
import io.ymusic.ui.resources.ymix_store_app_open
import io.ymusic.ui.resources.ymix_store_app_title
import io.ymusic.ui.resources.ymix_store_confirming
import io.ymusic.ui.resources.ymix_store_email_nudge
import io.ymusic.ui.resources.ymix_store_empty
import io.ymusic.ui.resources.ymix_store_error_billing_unavailable
import io.ymusic.ui.resources.ymix_store_error_invalid_purchase
import io.ymusic.ui.resources.ymix_store_error_network
import io.ymusic.ui.resources.ymix_store_error_other_account
import io.ymusic.ui.resources.ymix_store_error_play_unavailable
import io.ymusic.ui.resources.ymix_store_pending
import io.ymusic.ui.resources.ymix_store_purchase_blocked
import io.ymusic.ui.resources.ymix_store_thanks_added
import io.ymusic.ui.resources.ymix_tickets_word
import io.ymusic.ui.resources.ymusic_account_add_email
import io.ymusic.ymix.YmixMe
import io.ymusic.ymix.YmixProduct
import io.ymusic.ymix.YmixProductGroup
import io.ymusic.ymix.YmixProductKind
import io.ymusic.ymix.YmixRefusal
import io.ymusic.ymix.YmixStore
import io.ymusic.ymusicaccount.YmusicAccountState
import kmpcommon.log.Logger
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.getPluralString
import org.jetbrains.compose.resources.getString
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource
import projectcommon.error.NETWORK_CODE
import projectcommon.error.errorCode

/** Sizes of the ticket shop (SH-shop). */
private object ShopMetrics {
    val BalanceHeight = 48.dp
    val BalanceIcon = 18.dp
    val StubHeight = 96.dp
    val StubCorner = 16.dp

    /** The perforation's place across a stub, from the board (245 of 350). */
    const val StubSplit = 0.7f
    val NotchRadius = 9.dp
    val Perforation = 2.dp
    val PerforationInset = 14.dp
    val BuyHeight = 36.dp
    val NudgeIcon = 20.dp
    val NoticeCorner = 14.dp

    /** Off the spacing scale: the board's stub padding and the gap between blocks. */
    val StubPadding = 18.dp
    val BlockGap = 16.dp
}

/** The store's catalog as loaded: the service's products and, with [StoreBilling], Play's prices. */
internal sealed interface StoreLoad {
    data object Loading : StoreLoad

    class Ready(val products: List<YmixProduct>, val prices: Map<String, StorePrice>) : StoreLoad

    class Failed(val text: UiText) : StoreLoad
}

/**
 * The service's catalog with Play's prices, loaded while in composition; with billing, only what Play can sell. Until the
 * Support Development app is there to ask Play, the catalog's own prices.
 */
@Composable
internal fun rememberStoreLoad(store: YmixStore, billing: StoreBilling?, log: Logger?): Pair<StoreLoad, () -> Unit> {
    var attempt by remember { mutableIntStateOf(0) }
    var load by remember { mutableStateOf<StoreLoad>(StoreLoad.Loading) }
    val app = billing?.app?.collectAsStateWithLifecycle()?.value
    LaunchedEffect(attempt, app) {
        load = StoreLoad.Loading
        load = try {
            val products = store.products()
            val prices = when (app) {
                null -> emptyMap()
                StoreApp.READY -> billing?.prices(products).orEmpty()
                StoreApp.OUTDATED, StoreApp.MISSING -> products.associate { it.id to StorePrice(it.valueCents) }
            }
            StoreLoad.Ready(products.filter { billing == null || it.id in prices }, prices)
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            log?.captureStoreFailure(e, "ymix: loading the store failed")
            StoreLoad.Failed(storeErrorText(e))
        }
    }
    return load to { attempt++ }
}

/** One store page's purchases: opening Play's sheet for a product, and how the last purchase ended. */
@Stable
internal class StoreSession(
    private val billing: StoreBilling?,
    private val purchases: YmixPurchases?,
    private val log: Logger?,
    private val scope: CoroutineScope,
) {
    var launching by mutableStateOf(false)
        private set
    var outcome by mutableStateOf<StoreOutcome?>(null)

    /** A purchase needs the Support Development app first ([StoreAppDialog]). */
    var appNeeded by mutableStateOf(false)

    val canSell: Boolean get() = billing?.app?.value == StoreApp.READY

    /** [replacing]: the monthly coffee a monthly [product] takes the place of ([YmixPurchases.buy]). */
    fun buy(product: YmixProduct, replacing: MonthlyCoffee? = null) {
        val purchases = purchases ?: return
        if (!canSell) {
            appNeeded = true
            return
        }
        scope.launch {
            launching = true
            outcome = null
            try {
                purchases.buy(product, replacing)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                log?.captureStoreFailure(e, "ymix: opening Play's purchase sheet failed")
                outcome = StoreOutcome.Failed(e)
            } finally {
                launching = false
            }
        }
    }
}

@Composable
internal fun rememberStoreSession(graph: AppGraph, ymix: YmixServices, log: Logger?): StoreSession {
    val scope = rememberCoroutineScope()
    val session = remember(graph, ymix, log, scope) { StoreSession(graph.storeBilling, ymix.purchases, log, scope) }
    LaunchedEffect(session) { ymix.purchases?.outcomes?.collect { session.outcome = it } }
    return session
}

/**
 * The ticket shop (SH-shop), Get more's page: buying supports YMusic, and the service's ticket bundles come as the
 * thank-you, drawn as ticket stubs with Play's prices; an account with [YmixMe.purchaseBlocked] sees a notice instead.
 * Where the shell has no [StoreBilling] (desktop) it is only a dialog saying to buy in the Android app
 * (DK-desktop); until the Support Development app can sell, only [SupportAppDialog], and the shop once it can. A credited purchase turns the dialog into its thank-you ([PurchaseThanksBody]), with the nudge to add an
 * email ([onAddEmail]) on an account without a verified one.
 */
@Composable
internal fun YmixStoreDialog(
    graph: AppGraph,
    ymix: YmixServices,
    me: YmixMe?,
    serverNow: Long,
    onAddEmail: () -> Unit,
    onDismiss: () -> Unit,
    forLive: Boolean = false,
) {
    val store = ymix.store
    val billing = graph.storeBilling
    if (billing == null) {
        if (forLive) {
            BuyOnAndroidDialog(stringResource(Res.string.ymix_no_ticket_title), onDismiss, stringResource(Res.string.ymix_going_live_ticket))
        } else {
            BuyOnAndroidDialog(stringResource(Res.string.ymix_shop_support_title), onDismiss)
        }
        return
    }
    val app by billing.app.collectAsStateWithLifecycle()
    if (app != StoreApp.READY) {
        SupportAppDialog(billing, onDismiss)
        return
    }
    val log = remember(graph) { graph.logger?.fork("ymix-store") }
    val account = (ymix.accounts.state.collectAsStateWithLifecycle().value as? YmusicAccountState.SignedIn)?.account
    val (load, retry) = rememberStoreLoad(store, billing, log)
    val session = rememberStoreSession(graph, ymix, log)
    val confirming = ymix.purchases?.confirming?.collectAsStateWithLifecycle()?.value == true
    var thanks by remember { mutableStateOf<PurchaseThanks?>(null) }
    LaunchedEffect(session.outcome) {
        val granted = session.outcome as? StoreOutcome.Granted ?: return@LaunchedEffect
        thanks = PurchaseThanks.of(granted)
        session.outcome = null
    }

    val current = thanks
    if (current != null) {
        AccountSheet({ thanks = null }) {
            YmixPage(null, onBack = { thanks = null }, close = true) {
                PurchaseThanksBody(
                    current,
                    account?.nickname,
                    onSpend = onDismiss,
                    onAddEmail = if (account != null && account.email == null) onAddEmail else null,
                    onDone = { thanks = null },
                )
            }
        }
        return
    }
    AccountSheet(onDismiss) {
        YmixPage(stringResource(Res.string.ymix_shop_support_title), onBack = onDismiss) {
            Column(
                Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState())
                    .padding(start = DesignSpacing.Space16 + DesignSpacing.Space4, end = DesignSpacing.Space16 + DesignSpacing.Space4, top = DesignSpacing.Space4),
                verticalArrangement = Arrangement.spacedBy(ShopMetrics.BlockGap),
            ) {
                Text(stringResource(Res.string.ymix_shop_intro), style = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, color = DesignColors.InkMuted))
                if (me != null) TicketBalance(me.tickets(serverNow))
                when {
                    me?.purchaseBlocked == true -> PurchaseBlockedNotice()
                    load == StoreLoad.Loading -> StoreLoading()
                    load is StoreLoad.Failed -> StoreFailed(load.text, retry)
                    load is StoreLoad.Ready -> {
                        val packs = load.products.filter { it.group == YmixProductGroup.TICKETS && it.kind == YmixProductKind.CONSUMABLE && it.tickets > 0 }
                        if (packs.isEmpty()) {
                            Text(stringResource(Res.string.ymix_store_empty), style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted))
                        } else {
                            TicketStubs(packs, load.prices, enabled = !session.launching && !confirming, onBuy = session::buy)
                        }
                    }
                }
                StoreStatus(confirming, session.outcome)
                Spacer(Modifier.weight(1f))
                Text(
                    stringResource(Res.string.ymix_shop_small_print),
                    style = TextStyle(fontSize = 12.sp, lineHeight = 18.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
                    modifier = Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.Space4, vertical = DesignSpacing.Space24),
                )
            }
        }
    }
}

/** [SupportAppDialog] for a buy tapped before the app can sell. Closes once it can. */
@Composable
internal fun StoreAppDialog(session: StoreSession, billing: StoreBilling) {
    if (!session.appNeeded) return
    val app by billing.app.collectAsStateWithLifecycle()
    if (app == StoreApp.READY) {
        LaunchedEffect(session) { session.appNeeded = false }
        return
    }
    SupportAppDialog(billing) { session.appNeeded = false }
}

/** What buying needs first: the Support Development app from Google Play, or its update. */
@Composable
internal fun SupportAppDialog(billing: StoreBilling, onDismiss: () -> Unit) {
    ElevatedBarDialog(
        title = stringResource(Res.string.ymix_store_app_title),
        onDismiss = onDismiss,
        canScrollBackward = false,
        canScrollForward = false,
        maxWidth = 420.dp,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss)
            TextButton(onClick = billing::openAppPage) { Text(stringResource(Res.string.ymix_store_app_open), color = YmixAccent) }
        },
    ) {
        Text(
            stringResource(Res.string.ymix_store_app_body),
            style = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, color = DesignColors.Ink),
            modifier = Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space16),
        )
    }
}

/** A store page in [AccountSheet]: a back arrow and [title] over [content]. */
@Composable
internal fun YmixPage(title: String?, onBack: () -> Unit, close: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().height(DesignSpacing.Space48 + DesignSpacing.Space8).padding(horizontal = DesignSpacing.Space8),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4),
        ) {
            if (close) {
                ActionIcon(Icons.Default.Close, stringResource(Res.string.cd_close), hitSize = 44.dp, tint = DesignColors.Ink, onClick = onBack)
            } else {
                ActionIcon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(Res.string.cd_back), hitSize = 44.dp, tint = DesignColors.Ink, onClick = onBack)
            }
            title?.let {
                Text(it, style = TextStyle(fontSize = 18.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkStrong), modifier = Modifier.semantics { heading() })
            }
        }
        content()
    }
}

/** "You have 64 tickets" in its pill. */
@Composable
internal fun TicketBalance(held: Int) {
    val shape = RoundedCornerShape(50)
    val number = formatCount(held)
    val line = pluralStringResource(Res.plurals.ymix_shop_you_have, held, number)
    Row(
        Modifier.fillMaxWidth().height(ShopMetrics.BalanceHeight).clip(shape).background(DesignColors.SettingsCard).border(1.dp, DesignColors.Divider, shape)
            .padding(horizontal = DesignSpacing.Space16 - DesignSpacing.Space2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space2),
    ) {
        Icon(Icons.Outlined.ConfirmationNumber, null, Modifier.size(ShopMetrics.BalanceIcon), tint = YmixAccent)
        Text(
            boldPart(line, number, SpanStyle(fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong)),
            style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted, fontFeatureSettings = "tnum"),
        )
    }
}

/** The bundles, smallest first, all alike. */
@Composable
internal fun TicketStubs(packs: List<YmixProduct>, prices: Map<String, StorePrice>, enabled: Boolean, onBuy: (YmixProduct) -> Unit) {
    packs.sortedBy { it.tickets }.forEach { pack ->
        TicketStub(pack.tickets, prices[pack.id]?.shown, enabled = enabled) { onBuy(pack) }
    }
}

/** A ticket's outline: a rounded card with a round notch top and bottom where it tears, [split] across. */
private class StubShape(private val corner: Float, private val notch: Float, private val split: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val card = Path().apply { addRoundRect(RoundRect(Rect(Offset.Zero, size), corner, corner)) }
        val x = if (layoutDirection == LayoutDirection.Ltr) size.width * split else size.width * (1 - split)
        val notches = Path().apply {
            addOval(Rect(Offset(x, 0f), notch))
            addOval(Rect(Offset(x, size.height), notch))
        }
        return Outline.Generic(Path.combine(PathOperation.Difference, card, notches))
    }
}

@Composable
private fun TicketStub(count: Int, price: String?, enabled: Boolean, onBuy: () -> Unit) {
    val density = androidx.compose.ui.platform.LocalDensity.current
    val shape = remember(density) {
        with(density) { StubShape(ShopMetrics.StubCorner.toPx(), ShopMetrics.NotchRadius.toPx(), ShopMetrics.StubSplit) }
    }
    val edge = DesignColors.Outline
    val rtl = androidx.compose.ui.platform.LocalLayoutDirection.current == LayoutDirection.Rtl
    Row(
        Modifier.fillMaxWidth().height(ShopMetrics.StubHeight).clip(shape).background(DesignColors.SettingsCard).border(1.dp, edge, shape)
            .drawBehind {
                val x = if (rtl) size.width * (1 - ShopMetrics.StubSplit) else size.width * ShopMetrics.StubSplit
                val inset = ShopMetrics.PerforationInset.toPx()
                val dash = ShopMetrics.Perforation.toPx()
                drawLine(
                    edge,
                    Offset(x, inset),
                    Offset(x, size.height - inset),
                    strokeWidth = dash,
                    pathEffect = PathEffect.dashPathEffect(floatArrayOf(dash * 3, dash * 2)),
                )
            },
    ) {
        Column(
            Modifier.weight(ShopMetrics.StubSplit).fillMaxHeight().padding(horizontal = ShopMetrics.StubPadding, vertical = DesignSpacing.Space16 - DesignSpacing.Space2),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                stringResource(Res.string.ymix_shop_admit).uppercase(),
                style = TextStyle(fontSize = 11.sp, fontWeight = FontWeight.ExtraBold, letterSpacing = 1.sp, color = DesignColors.InkMuted),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
                Text(
                    formatCount(count),
                    style = TextStyle(fontSize = 36.sp, lineHeight = 36.sp, fontWeight = FontWeight.Black, color = DesignColors.InkStrong, fontFeatureSettings = "tnum"),
                    modifier = Modifier.alignByBaseline(),
                )
                Text(
                    pluralStringResource(Res.plurals.ymix_tickets_word, count),
                    style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkMuted),
                    modifier = Modifier.alignByBaseline(),
                )
            }
        }
        Column(
            Modifier.weight(1f - ShopMetrics.StubSplit).fillMaxHeight().padding(horizontal = DesignSpacing.Space8),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8, Alignment.CenterVertically),
        ) {
            price?.let { Text(it, style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong), maxLines = 1) }
            Box(
                Modifier.height(ShopMetrics.BuyHeight).focusClip(RoundedCornerShape(50))
                    .background(YmixAccentSoft)
                    .border(1.dp, YmixAccent.copy(alpha = 0.35f), RoundedCornerShape(50))
                    .clickable(enabled = enabled, role = Role.Button, onClick = onBuy)
                    .padding(horizontal = ShopMetrics.StubPadding),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    stringResource(Res.string.ymix_shop_buy),
                    style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.ExtraBold, color = YmixAccent),
                    maxLines = 1,
                )
            }
        }
    }
}

/** In place of the products for an account whose purchases are paused ([YmixMe.purchaseBlocked]). */
@Composable
internal fun PurchaseBlockedNotice() {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(ShopMetrics.NoticeCorner)).background(DesignColors.SettingsCard)
            .border(1.dp, DesignColors.Divider, RoundedCornerShape(ShopMetrics.NoticeCorner)).padding(DesignSpacing.Space16),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4),
    ) {
        Icon(Icons.Outlined.Info, null, Modifier.size(ShopMetrics.NudgeIcon), tint = DesignColors.InkMuted)
        Text(stringResource(Res.string.ymix_store_purchase_blocked), style = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, color = DesignColors.Ink))
    }
}

@Composable
internal fun StoreLoading() {
    Box(Modifier.fillMaxWidth().heightIn(min = 120.dp), contentAlignment = Alignment.Center) {
        CircularProgressIndicator(Modifier.size(28.dp), color = YmixAccent, strokeWidth = 3.dp)
    }
}

@Composable
internal fun StoreFailed(text: UiText, onRetry: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4)) {
        Text(text.resolve(), style = TextStyle(fontSize = 14.sp, color = MaterialTheme.colorScheme.error))
        TextButton(onClick = onRetry) { Text(stringResource(Res.string.retry), color = YmixAccent) }
    }
}

/** A purchase being confirmed, else how the last one ended. */
@Composable
internal fun StoreStatus(confirming: Boolean, outcome: StoreOutcome?) {
    when {
        confirming -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
            CircularProgressIndicator(Modifier.size(18.dp), color = YmixAccent, strokeWidth = 2.dp)
            Text(stringResource(Res.string.ymix_store_confirming), style = TextStyle(fontSize = 14.sp, color = DesignColors.Ink))
        }
        outcome != null -> OutcomeLine(outcome)
    }
}

@Composable
private fun OutcomeLine(outcome: StoreOutcome) {
    val (text, color) = when (outcome) {
        is StoreOutcome.Granted -> pluralStringResource(Res.plurals.ymix_store_thanks_added, outcome.tickets, outcome.tickets) to YmixAccent
        StoreOutcome.Pending -> stringResource(Res.string.ymix_store_pending) to DesignColors.Ink
        is StoreOutcome.Failed -> storeErrorText(outcome.error).resolve() to MaterialTheme.colorScheme.error
    }
    Text(
        text,
        style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Medium, color = color),
        modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(DesignColors.SurfaceElevated).padding(DesignSpacing.Space16),
    )
}

@Composable
internal fun EmailNudge(onAddEmail: () -> Unit) {
    Column(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(WarnSoft).padding(DesignSpacing.Space16),
        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
            Icon(Icons.Outlined.WarningAmber, null, Modifier.size(20.dp), tint = WarnInk)
            Text(stringResource(Res.string.ymix_store_email_nudge), style = TextStyle(fontSize = 14.sp, color = WarnInk, lineHeight = 20.sp))
        }
        StoreButton(stringResource(Res.string.ymusic_account_add_email), WarnInk, WarnSoft, onClick = onAddEmail)
    }
}

/** Get more where Play can't sell (DK-desktop): only that purchases happen in the Android app. */
@Composable
internal fun BuyOnAndroidDialog(title: String, onDismiss: () -> Unit, need: String? = null) {
    ElevatedBarDialog(
        title = title,
        onDismiss = onDismiss,
        canScrollBackward = false,
        canScrollForward = false,
        maxWidth = 420.dp,
        buttons = { DialogSecondaryButton(stringResource(Res.string.cd_close), onClick = onDismiss) },
    ) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space24),
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
        ) {
            need?.let { Text(it, style = TextStyle(fontSize = 15.sp, color = DesignColors.Ink)) }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4),
            ) {
                Icon(Icons.Outlined.PhoneAndroid, null, Modifier.size(24.dp), tint = DesignColors.InkMuted)
                Text(stringResource(Res.string.ymix_buy_on_android), style = TextStyle(fontSize = 15.sp, color = DesignColors.Ink))
            }
        }
    }
}

@Composable
internal fun StoreButton(text: String, color: Color, ink: Color, enabled: Boolean = true, modifier: Modifier = Modifier, onClick: () -> Unit) {
    Box(
        modifier.fillMaxWidth().heightIn(min = 48.dp).focusClip(RoundedCornerShape(50))
            .background(if (enabled) color else color.copy(alpha = 0.4f))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = DesignSpacing.Space16),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            style = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.ExtraBold, color = ink),
            maxLines = 1,
            autoSize = TextAutoSize.StepBased(minFontSize = 12.sp, maxFontSize = 16.sp),
        )
    }
}

/** A store failure for the user: a refusal or Play's verdict as its own sentence, otherwise ymix's wording or a code. */
internal fun storeErrorText(error: Throwable): UiText {
    val code = error.errorCode() ?: "E94009"
    val resource = when (code) {
        "${YmixRefusal.REFUSAL_PREFIX}invalid_purchase" -> Res.string.ymix_store_error_invalid_purchase
        "${YmixRefusal.REFUSAL_PREFIX}purchase_other_account" -> Res.string.ymix_store_error_other_account
        "${YmixRefusal.REFUSAL_PREFIX}billing_unavailable" -> Res.string.ymix_store_error_billing_unavailable
        "${YmixRefusal.REFUSAL_PREFIX}already_claimed" -> Res.string.ymix_claim_taken
        "${YmixRefusal.REFUSAL_PREFIX}not_licensed" -> Res.string.ymix_claim_not_bought
        StoreBillingException.PLAY_UNAVAILABLE -> Res.string.ymix_store_error_play_unavailable
        NETWORK_CODE -> Res.string.ymix_store_error_network
        else -> null
    }
    return when {
        resource != null -> UiText.Resource(resource)
        code.startsWith(YmixRefusal.REFUSAL_PREFIX) -> ymixErrorText(error)
        else -> errorText(code)
    }
}

/** [outcome] as one line for a snackbar, off composition. */
internal suspend fun loadStoreOutcomeText(outcome: StoreOutcome): String = when (outcome) {
    is StoreOutcome.Granted -> getPluralString(Res.plurals.ymix_store_thanks_added, outcome.tickets, outcome.tickets)
    StoreOutcome.Pending -> getString(Res.string.ymix_store_pending)
    is StoreOutcome.Failed -> storeErrorText(outcome.error).load()
}
