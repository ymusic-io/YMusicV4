package io.ymusic.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.outlined.ConfirmationNumber
import androidx.compose.material.icons.outlined.LocalCafe
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathOperation
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_close
import io.ymusic.ui.resources.ymix_coffee_buy
import io.ymusic.ui.resources.ymix_coffee_count
import io.ymusic.ui.resources.ymix_coffee_monthly
import io.ymusic.ui.resources.ymix_coffee_monthly_note
import io.ymusic.ui.resources.ymix_coffee_one_time
import io.ymusic.ui.resources.ymix_coffee_subscribe
import io.ymusic.ui.resources.ymix_coffee_support_body
import io.ymusic.ui.resources.ymix_coffee_tickets
import io.ymusic.ui.resources.ymix_coffee_title
import io.ymusic.ui.resources.ymix_shop_small_print
import io.ymusic.ui.resources.ymix_store_empty
import io.ymusic.ui.resources.ymix_store_move_coffee
import io.ymusic.ui.resources.ymix_store_move_coffee_body
import io.ymusic.ui.resources.ymix_store_per_month
import io.ymusic.ui.resources.ymix_thanks_badge
import io.ymusic.ui.resources.ymix_thanks_badge_first
import io.ymusic.ui.resources.ymix_thanks_badge_next
import io.ymusic.ui.resources.ymix_thanks_done
import io.ymusic.ui.resources.ymix_thanks_premium
import io.ymusic.ui.resources.ymix_thanks_premium_body
import io.ymusic.ui.resources.ymix_thanks_spend
import io.ymusic.ui.resources.ymix_thanks_support_body
import io.ymusic.ui.resources.ymix_thanks_tickets_body
import io.ymusic.ui.resources.ymix_thanks_title
import io.ymusic.ui.resources.ymix_tickets_word
import io.ymusic.ymix.YmixBadge
import io.ymusic.ymix.YmixMe
import io.ymusic.ymix.YmixProduct
import io.ymusic.ymix.YmixProductGroup
import io.ymusic.ymix.YmixProductKind
import io.ymusic.ymusicaccount.YmusicAccountState
import org.jetbrains.compose.resources.pluralStringResource
import org.jetbrains.compose.resources.stringResource

/** Buy me a coffee's own browns (CF-coffee): the cup on its plate, a chosen card, the buy button. */
private val CoffeeInk: Color @Composable get() = if (DesignColors.isDark) Color(0xFFF6C9A6) else Color(0xFF8A4A1F)
private val OnCoffee: Color @Composable get() = if (DesignColors.isDark) Color(0xFF2A160B) else Color.White
private val CoffeePlate: Color @Composable get() = if (DesignColors.isDark) Color(0xFF3D261A) else Color(0xFFFCEBDD)
private val CoffeeChosen: Color @Composable get() = if (DesignColors.isDark) Color(0xFF2A1D14) else Color(0xFFFDF3EA)

/** Sizes of the coffee page (CF-coffee) and a purchase's thank-you (PB-thanks-first, PB-thanks-badge). */
private object CoffeeMetrics {
    val PageMaxWidth = 560.dp
    val Plate = 64.dp
    val PlateIcon = 32.dp
    val ThanksPlate = 80.dp
    val ThanksPlateIcon = 40.dp
    val TabsHeight = 46.dp
    val TabHeight = 38.dp
    val CardHeight = 92.dp
    val CardCorner = 16.dp
    val CardIcon = 16.dp
    val BuyHeight = 52.dp
    val StubHeight = 88.dp
    val StubNotch = 9.dp
    val StubIcon = 28.dp
    val ThanksCardPlate = 40.dp
    val ThanksCardIcon = 22.dp

    /** Off the spacing scale: the boards' gaps between blocks and cards. */
    val BlockGap = 18.dp
    val CardGap = 10.dp
}

/** Where Buy me a coffee is listed: wherever ymix has a service and Play can sell (Android only). */
internal fun coffeeListed(graph: AppGraph): Boolean = graph.offersYmixShop && graph.ymixStore != null && graph.storeBilling != null

/**
 * A purchase the service credited, for the thank-you: [coffees] for a coffee (null for a ticket bundle), the [tickets] it
 * gave, whether it made the account Premium, and the badge it awarded with the one it replaces.
 */
internal class PurchaseThanks(
    val coffees: Int?,
    val tickets: Int,
    val premiumAwarded: Boolean,
    val badgeAwarded: YmixBadge?,
    val badgeBefore: YmixBadge?,
) {
    companion object {
        fun of(granted: StoreOutcome.Granted): PurchaseThanks = PurchaseThanks(
            coffees = if (granted.productId.startsWith(COFFEE_PREFIX)) coffeeCount(granted.productId) ?: 1 else null,
            tickets = granted.tickets,
            premiumAwarded = granted.premiumAwarded,
            badgeAwarded = granted.badgeAwarded,
            badgeBefore = granted.badgeBefore?.takeIf { it != granted.badgeAwarded },
        )
    }
}

/**
 * The drawer's Buy me a coffee (CF-coffee): One-time or Monthly, the service's coffee products with Play's prices and the
 * tickets each comes with as a thank-you, bought with Play Billing; a credited coffee turns the page into the thank-you
 * ([PurchaseThanksBody]). An account with [YmixMe.purchaseBlocked] sees a notice in place of the coffees.
 */
@Composable
internal fun CoffeeScreen(graph: AppGraph) {
    val store = graph.ymixStore ?: return
    val billing = graph.storeBilling ?: return
    val log = remember(graph) { graph.logger?.fork("ymix-coffee") }
    val accounts = graph.ymusicAccounts
    val account = (accounts?.state?.collectAsStateWithLifecycle()?.value as? YmusicAccountState.SignedIn)?.account
    val roomState = graph.ymixRoom?.state?.collectAsStateWithLifecycle()?.value
    val me = roomState?.me
    val (load, retry) = rememberStoreLoad(store, billing, log)
    val session = rememberStoreSession(graph, log)
    val confirming = graph.ymixPurchases?.confirming?.collectAsStateWithLifecycle()?.value == true
    val moveOffer = graph.ymixPurchases?.moveOffer?.collectAsStateWithLifecycle()?.value
    var monthly by rememberSaveable { mutableStateOf(false) }
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    var thanks by remember { mutableStateOf<PurchaseThanks?>(null) }
    var showAccount by remember { mutableStateOf(false) }
    var accountOnEmail by remember { mutableStateOf(false) }

    LaunchedEffect(session.outcome) {
        val granted = session.outcome as? StoreOutcome.Granted ?: return@LaunchedEffect
        if (!granted.productId.startsWith(COFFEE_PREFIX)) return@LaunchedEffect
        thanks = PurchaseThanks.of(granted)
        session.outcome = null
    }

    val current = thanks
    if (current != null) {
        val navigate = LocalNavigateToSection.current
        CoffeeThanksPage(
            current,
            account?.nickname,
            onSpend = if (graph.ymixRoom != null) ({ navigate(AppSection.Ymix) }) else null,
            onAddEmail = if (account != null && account.email == null) ({
                accountOnEmail = true
                showAccount = true
            }) else null,
            onDone = { thanks = null },
        )
    } else {
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = LocalMiniPlayerInset.current),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Column(
                Modifier.widthIn(max = CoffeeMetrics.PageMaxWidth).fillMaxWidth()
                    .padding(start = DesignSpacing.Space16 + DesignSpacing.Space4, end = DesignSpacing.Space16 + DesignSpacing.Space4, top = DesignSpacing.Space8, bottom = DesignSpacing.Space24),
                verticalArrangement = Arrangement.spacedBy(CoffeeMetrics.BlockGap),
            ) {
                CoffeeHeader()
                CoffeeTabs(monthly) { monthly = it }
                when {
                    me?.purchaseBlocked == true -> PurchaseBlockedNotice()
                    load == StoreLoad.Loading -> StoreLoading()
                    load is StoreLoad.Failed -> StoreFailed(load.text, retry)
                    load is StoreLoad.Ready -> {
                        val kind = if (monthly) YmixProductKind.SUBSCRIPTION else YmixProductKind.CONSUMABLE
                        val coffees = load.products.filter { it.group == YmixProductGroup.COFFEE && it.kind == kind }
                            .sortedWith(compareBy({ coffeeCount(it.id) ?: Int.MAX_VALUE }, { it.valueCents }))
                        if (coffees.isEmpty()) {
                            Text(stringResource(Res.string.ymix_store_empty), style = TextStyle(fontSize = 14.sp, color = DesignColors.InkMuted))
                        } else {
                            val pick = coffees.firstOrNull { it.id == chosen } ?: coffees.first()
                            CoffeeGrid(coffees, load.prices, pick.id, monthly) { chosen = it.id }
                            val price = load.prices[pick.id]?.shown?.let { if (monthly) stringResource(Res.string.ymix_store_per_month, it) else it }
                            val cups = coffeeCount(pick.id) ?: 1
                            StoreButton(
                                text = when {
                                    price == null -> pluralStringResource(Res.plurals.ymix_coffee_count, cups, cups)
                                    monthly -> pluralStringResource(Res.plurals.ymix_coffee_subscribe, cups, cups, price)
                                    else -> pluralStringResource(Res.plurals.ymix_coffee_buy, cups, cups, price)
                                },
                                color = CoffeeInk,
                                ink = OnCoffee,
                                enabled = !session.launching && !confirming,
                                modifier = Modifier.height(CoffeeMetrics.BuyHeight),
                            ) {
                                if (account == null && session.canSell) {
                                    showAccount = true
                                } else {
                                    session.buy(pick)
                                }
                            }
                        }
                    }
                }
                if (moveOffer != null) {
                    Column(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(CoffeeMetrics.CardCorner)).background(CoffeePlate).padding(DesignSpacing.Space16),
                        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
                    ) {
                        Text(stringResource(Res.string.ymix_store_move_coffee_body), style = TextStyle(fontSize = 14.sp, color = CoffeeInk))
                        StoreButton(stringResource(Res.string.ymix_store_move_coffee), CoffeeInk, OnCoffee, enabled = !confirming) { graph.ymixPurchases?.moveHere() }
                    }
                }
                StoreStatus(confirming, session.outcome)
                if (monthly) {
                    Text(
                        stringResource(Res.string.ymix_coffee_monthly_note),
                        style = TextStyle(fontSize = 12.sp, lineHeight = 18.sp, color = DesignColors.InkMuted, textAlign = TextAlign.Center),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                Text(
                    stringResource(Res.string.ymix_shop_small_print),
                    style = TextStyle(fontSize = 12.sp, lineHeight = 18.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
    StoreAppDialog(session, billing)
    if (showAccount && accounts != null) {
        YmusicAccountDialog(accounts, graph.logger, closeOnSignIn = true, startOnEmail = accountOnEmail) {
            showAccount = false
            accountOnEmail = false
        }
    }
}

internal const val COFFEE_PREFIX = "coffee"

@Composable
internal fun CoffeeHeader() {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
        Box(Modifier.size(CoffeeMetrics.Plate).clip(CircleShape).background(CoffeePlate), contentAlignment = Alignment.Center) {
            Icon(Icons.Outlined.LocalCafe, null, Modifier.size(CoffeeMetrics.PlateIcon), tint = CoffeeInk)
        }
        Text(stringResource(Res.string.ymix_coffee_title), style = TextStyle(fontSize = 20.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong))
        Text(
            stringResource(Res.string.ymix_coffee_support_body),
            style = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, color = DesignColors.InkMuted, textAlign = TextAlign.Center),
            modifier = Modifier.widthIn(max = 300.dp),
        )
    }
}

@Composable
internal fun CoffeeTabs(monthly: Boolean, onSelect: (Boolean) -> Unit) {
    val shape = RoundedCornerShape(50)
    Row(
        Modifier.fillMaxWidth().height(CoffeeMetrics.TabsHeight).clip(shape).background(DesignColors.SettingsCard).border(1.dp, DesignColors.Divider, shape)
            .padding(DesignSpacing.Space4).selectableGroup(),
    ) {
        listOf(false to Res.string.ymix_coffee_one_time, true to Res.string.ymix_coffee_monthly).forEach { (isMonthly, label) ->
            val selected = isMonthly == monthly
            Box(
                Modifier.weight(1f).height(CoffeeMetrics.TabHeight).clip(shape)
                    .background(if (selected) DesignColors.Outline else Color.Transparent)
                    .selectable(selected = selected, role = Role.Tab) { onSelect(isMonthly) },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    stringResource(label),
                    style = TextStyle(
                        fontSize = 14.sp,
                        fontWeight = if (selected) FontWeight.Bold else FontWeight.SemiBold,
                        color = if (selected) DesignColors.InkStrong else DesignColors.InkMuted,
                    ),
                )
            }
        }
    }
}

/** The coffees two to a row, an odd first one across the row: the cups, Play's price, and the tickets each comes with. */
@Composable
internal fun CoffeeGrid(coffees: List<YmixProduct>, prices: Map<String, StorePrice>, chosen: String?, monthly: Boolean, onChoose: (YmixProduct) -> Unit) {
    val rows = if (coffees.size % 2 == 1) listOf(coffees.take(1)) + coffees.drop(1).chunked(2) else coffees.chunked(2)
    Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(CoffeeMetrics.CardGap)) {
        rows.forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(CoffeeMetrics.CardGap)) {
                row.forEach { coffee ->
                    val price = prices[coffee.id]?.shown?.let { if (monthly) stringResource(Res.string.ymix_store_per_month, it) else it }
                    CoffeeCard(coffee, price, selected = coffee.id == chosen, modifier = Modifier.weight(1f)) { onChoose(coffee) }
                }
            }
        }
    }
}

@Composable
private fun CoffeeCard(coffee: YmixProduct, price: String?, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(CoffeeMetrics.CardCorner)
    val cups = coffeeCount(coffee.id) ?: 1
    Column(
        modifier.height(CoffeeMetrics.CardHeight).clip(shape)
            .background(if (selected) CoffeeChosen else DesignColors.SettingsCard)
            .border(if (selected) 2.dp else 1.dp, if (selected) CoffeeInk else DesignColors.Divider, shape)
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .padding(horizontal = DesignSpacing.Space16 - DesignSpacing.Space2, vertical = DesignSpacing.Space8 + DesignSpacing.Space4),
        verticalArrangement = Arrangement.SpaceBetween,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2)) {
            Icon(Icons.Outlined.LocalCafe, null, Modifier.size(CoffeeMetrics.CardIcon), tint = CoffeeInk)
            Text(pluralStringResource(Res.plurals.ymix_coffee_count, cups, cups), style = TextStyle(fontSize = 13.sp, fontWeight = FontWeight.Bold, color = CoffeeInk), maxLines = 1)
        }
        Text(price.orEmpty(), style = TextStyle(fontSize = 20.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong), maxLines = 1)
        Text(
            pluralStringResource(Res.plurals.ymix_coffee_tickets, coffee.tickets, formatCount(coffee.tickets)),
            style = TextStyle(fontSize = 12.sp, fontWeight = FontWeight.SemiBold, color = YmixAccent),
            maxLines = 1,
        )
    }
}

/** The coffee page's thank-you: the page's bar holds only its close. */
@Composable
private fun CoffeeThanksPage(thanks: PurchaseThanks, nickname: String?, onSpend: (() -> Unit)?, onAddEmail: (() -> Unit)?, onDone: () -> Unit) {
    PlatformBackHandler(enabled = true, onBack = onDone)
    ReplaceAppBar(enabled = true) {
        AppBarRow { ActionIcon(Icons.Default.Close, stringResource(Res.string.cd_close), onClick = onDone) }
    }
    PurchaseThanksBody(thanks, nickname, onSpend, onAddEmail, onDone)
}

/**
 * A purchase's thank-you (PB-thanks-first, PB-thanks-badge): thanks by [nickname], the tickets it gave as a ticket stub,
 * then what else it brought: Premium the first time, a new donor badge when one was awarded. [onSpend] goes to ymix,
 * [onDone] back.
 */
@Composable
internal fun PurchaseThanksBody(thanks: PurchaseThanks, nickname: String?, onSpend: (() -> Unit)?, onAddEmail: (() -> Unit)?, onDone: () -> Unit) {
    val coffees = thanks.coffees
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = LocalMiniPlayerInset.current),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Column(
            Modifier.widthIn(max = CoffeeMetrics.PageMaxWidth).fillMaxWidth()
                .padding(start = DesignSpacing.Space24, end = DesignSpacing.Space24, top = DesignSpacing.Space8),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space16),
        ) {
            Box(
                Modifier.size(CoffeeMetrics.ThanksPlate).clip(CircleShape).background(if (coffees != null) CoffeePlate else YmixAccentSoft),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    if (coffees != null) Icons.Outlined.LocalCafe else Icons.Outlined.ConfirmationNumber,
                    null,
                    Modifier.size(CoffeeMetrics.ThanksPlateIcon),
                    tint = if (coffees != null) CoffeeInk else YmixAccent,
                )
            }
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2)) {
                Text(
                    stringResource(Res.string.ymix_thanks_title, nickname.orEmpty()),
                    style = TextStyle(fontSize = 26.sp, fontWeight = FontWeight.Black, color = DesignColors.InkStrong, textAlign = TextAlign.Center),
                    modifier = Modifier.semantics { heading() },
                )
                Text(
                    if (coffees != null) {
                        pluralStringResource(Res.plurals.ymix_thanks_support_body, coffees, coffees)
                    } else {
                        stringResource(Res.string.ymix_thanks_tickets_body)
                    },
                    style = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, color = DesignColors.InkMuted, textAlign = TextAlign.Center),
                )
            }
            GrantedStub(thanks.tickets)
            if (thanks.premiumAwarded) {
                ThanksCard(
                    plate = { CardPlate(YmixAccentSoft) { Icon(Icons.AutoMirrored.Outlined.Chat, null, Modifier.size(CoffeeMetrics.ThanksCardIcon), tint = YmixAccent) } },
                    title = AnnotatedString(stringResource(Res.string.ymix_thanks_premium)),
                    body = stringResource(Res.string.ymix_thanks_premium_body),
                )
            }
            thanks.badgeAwarded?.let { badge ->
                val name = badgeDonorName(badge)
                val before = thanks.badgeBefore
                ThanksCard(
                    plate = { BadgePlate(badge, CoffeeMetrics.ThanksCardPlate, CoffeeMetrics.ThanksCardIcon) },
                    title = boldPart(stringResource(Res.string.ymix_thanks_badge, name), name, SpanStyle(color = badgeColors(badge).ink)),
                    body = if (before != null) {
                        stringResource(Res.string.ymix_thanks_badge_next, badgeName(before))
                    } else {
                        stringResource(Res.string.ymix_thanks_badge_first)
                    },
                )
            }
            onAddEmail?.let { EmailNudge(it) }
        }
        Column(
            Modifier.widthIn(max = CoffeeMetrics.PageMaxWidth).fillMaxWidth()
                .padding(start = DesignSpacing.Space16 + DesignSpacing.Space4, end = DesignSpacing.Space16 + DesignSpacing.Space4, top = DesignSpacing.Space24, bottom = DesignSpacing.Space24),
            verticalArrangement = Arrangement.spacedBy(CoffeeMetrics.CardGap),
        ) {
            onSpend?.let { StoreButton(stringResource(Res.string.ymix_thanks_spend), YmixAccent, OnYmixAccent, modifier = Modifier.height(CoffeeMetrics.BuyHeight), onClick = it) }
            Box(
                Modifier.fillMaxWidth().heightIn(min = DesignSpacing.Space48 - DesignSpacing.Space4).clip(RoundedCornerShape(50)).clickable(role = Role.Button, onClick = onDone),
                contentAlignment = Alignment.Center,
            ) {
                Text(stringResource(Res.string.ymix_thanks_done), style = TextStyle(fontSize = 14.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkMuted))
            }
        }
    }
}

@Composable
private fun CardPlate(color: Color, icon: @Composable () -> Unit) {
    Box(Modifier.size(CoffeeMetrics.ThanksCardPlate).clip(CircleShape).background(color), contentAlignment = Alignment.Center) { icon() }
}

/** One thing the purchase brought: its [plate], [title] and a line under it. */
@Composable
private fun ThanksCard(plate: @Composable () -> Unit, title: AnnotatedString, body: String) {
    val shape = RoundedCornerShape(CoffeeMetrics.CardCorner)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(DesignColors.SettingsCard).border(1.dp, DesignColors.Divider, shape)
            .padding(horizontal = DesignSpacing.Space16, vertical = DesignSpacing.Space16 - DesignSpacing.Space2)
            .semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4),
    ) {
        plate()
        Column(verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space2)) {
            Text(title, style = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong))
            Text(body, style = TextStyle(fontSize = 12.sp, lineHeight = 17.sp, color = DesignColors.InkMuted))
        }
    }
}

/** A ticket's outline lying across: a rounded card with a round notch at each end. */
private class SideNotchShape(private val corner: Float, private val notch: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        val card = Path().apply { addRoundRect(RoundRect(Rect(Offset.Zero, size), corner, corner)) }
        val notches = Path().apply {
            addOval(Rect(Offset(0f, size.height / 2), notch))
            addOval(Rect(Offset(size.width, size.height / 2), notch))
        }
        return Outline.Generic(Path.combine(PathOperation.Difference, card, notches))
    }
}

/** "+12 tickets" on a ticket stub. */
@Composable
private fun GrantedStub(tickets: Int) {
    val density = LocalDensity.current
    val shape = remember(density) { with(density) { SideNotchShape(CoffeeMetrics.CardCorner.toPx(), CoffeeMetrics.StubNotch.toPx()) } }
    Row(
        Modifier.fillMaxWidth().height(CoffeeMetrics.StubHeight).clip(shape).background(YmixAccentSoft).border(1.dp, YmixAccent.copy(alpha = 0.45f), shape),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4, Alignment.CenterHorizontally),
    ) {
        Icon(Icons.Outlined.ConfirmationNumber, null, Modifier.size(CoffeeMetrics.StubIcon), tint = YmixAccent)
        Text("+${formatCount(tickets)}", style = TextStyle(fontSize = 34.sp, fontWeight = FontWeight.Black, color = YmixAccent, fontFeatureSettings = "tnum"))
        Text(pluralStringResource(Res.plurals.ymix_tickets_word, tickets), style = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.Bold, color = DesignColors.InkMuted))
    }
}
