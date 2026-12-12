package io.ymusic.ui

import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.indication
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Chat
import androidx.compose.material.icons.automirrored.outlined.OpenInNew
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.outlined.ConfirmationNumber
import androidx.compose.material.icons.outlined.LocalCafe
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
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
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.ymusic.ui.resources.Res
import io.ymusic.ui.resources.cd_close
import io.ymusic.ui.resources.dialog_cancel
import io.ymusic.ui.resources.feedback_continue
import io.ymusic.ui.resources.ymix_coffee_buy
import io.ymusic.ui.resources.ymix_coffee_change_body
import io.ymusic.ui.resources.ymix_coffee_change_title
import io.ymusic.ui.resources.ymix_coffee_count
import io.ymusic.ui.resources.ymix_coffee_manage
import io.ymusic.ui.resources.ymix_coffee_monthly
import io.ymusic.ui.resources.ymix_coffee_monthly_count
import io.ymusic.ui.resources.ymix_coffee_one_time
import io.ymusic.ui.resources.ymix_coffee_subscribe
import io.ymusic.ui.resources.ymix_coffee_support_body
import io.ymusic.ui.resources.ymix_coffee_tickets
import io.ymusic.ui.resources.ymix_coffee_tickets_monthly
import io.ymusic.ui.resources.ymix_coffee_title
import io.ymusic.ui.resources.ymix_coffee_your_plan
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

/**
 * Buy me a coffee's shades of the theme accent (CF2): [plate] behind the cup, [chosen] a picked card's fill, and the accent
 * moved only as far as contrast needs on every ground of the page: [line] (3:1) for borders and icons, [ink] (4.5:1) for text.
 */
@Immutable
internal class CoffeeColors(val plate: Color, val chosen: Color, val line: Color, val ink: Color)

@Composable
internal fun rememberCoffeeColors(): CoffeeColors {
    val palette = DesignColors
    val plate = MaterialTheme.colorScheme.primaryContainer
    val chosen = YmixAccentSoft
    return remember(palette, plate, chosen) {
        val grounds = listOf(palette.Surface, palette.SettingsCard, plate, chosen)
        CoffeeColors(
            plate = plate,
            chosen = chosen,
            line = readableOn(palette.Accent, grounds, ratio = 3f, dark = palette.isDark),
            ink = readableOn(palette.Accent, grounds, ratio = 4.5f, dark = palette.isDark),
        )
    }
}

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
    val ManageHeight = 44.dp
    val ManageIcon = 18.dp
    val Outline = 1.5.dp

    /** The "Your plan" tag, straddling its card's top edge. */
    val PlanTagHeight = 18.dp

    /** Off the spacing scale: the boards' gaps between blocks and cards. */
    val BlockGap = 18.dp
    val CardGap = 10.dp
}

/** Where Buy me a coffee is listed: wherever ymix has a service ([ymix]) and Play can sell (Android only). */
internal fun coffeeListed(graph: AppGraph, ymix: YmixServices?): Boolean = graph.offersYmixShop && ymix != null && graph.storeBilling != null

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
internal fun CoffeeScreen(graph: AppGraph, ymix: YmixServices) {
    val store = ymix.store
    val billing = graph.storeBilling ?: return
    val log = remember(graph) { graph.logger?.fork("ymix-coffee") }
    val accounts = ymix.accounts
    val account = (accounts.state.collectAsStateWithLifecycle().value as? YmusicAccountState.SignedIn)?.account
    val roomState = ymix.room.state.collectAsStateWithLifecycle().value
    val me = roomState.me
    val (load, retry) = rememberStoreLoad(store, billing, log)
    val session = rememberStoreSession(graph, ymix, log)
    val confirming = ymix.purchases?.confirming?.collectAsStateWithLifecycle()?.value == true
    val moveOffer = ymix.purchases?.moveOffer?.collectAsStateWithLifecycle()?.value
    val plan = ymix.purchases?.monthly?.collectAsStateWithLifecycle()?.value
    var monthly by rememberSaveable { mutableStateOf(false) }
    var chosen by rememberSaveable { mutableStateOf<String?>(null) }
    var changing by remember { mutableStateOf(false) }
    var thanks by remember { mutableStateOf<PurchaseThanks?>(null) }
    var showAccount by remember { mutableStateOf(false) }
    var accountOnEmail by remember { mutableStateOf(false) }
    val colors = rememberCoffeeColors()
    val uriHandler = LocalUriHandler.current

    LaunchedEffect(ymix.purchases) { ymix.purchases?.refreshMonthly() }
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
            onSpend = { navigate(AppSection.Ymix) },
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
                CoffeeHeader(colors)
                CoffeeTabs(monthly) { monthly = it }
                if (monthly && plan != null) {
                    CoffeePlan(plan, colors) { uriHandler.openUri(billing.subscriptionPage(plan.productId)) }
                }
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
                            val yourPlan = plan?.productId?.takeIf { monthly }
                            val pick = coffees.firstOrNull { it.id == chosen } ?: coffees.firstOrNull { it.id == yourPlan } ?: coffees.first()
                            CoffeeGrid(coffees, load.prices, pick.id, yourPlan, monthly, colors) { chosen = it.id }
                            val price = load.prices[pick.id]?.shown?.let { if (monthly) stringResource(Res.string.ymix_store_per_month, it) else it }
                            val cups = coffeeCount(pick.id) ?: 1
                            StoreButton(
                                text = when {
                                    price == null -> pluralStringResource(Res.plurals.ymix_coffee_count, cups, cups)
                                    monthly -> pluralStringResource(Res.plurals.ymix_coffee_subscribe, cups, cups, price)
                                    else -> pluralStringResource(Res.plurals.ymix_coffee_buy, cups, cups, price)
                                },
                                color = DesignColors.Accent,
                                ink = DesignColors.OnAccent,
                                enabled = !session.launching && !confirming && pick.id != yourPlan,
                                modifier = Modifier.height(CoffeeMetrics.BuyHeight),
                            ) {
                                when {
                                    account == null && session.canSell -> showAccount = true
                                    monthly && plan != null -> changing = true
                                    else -> session.buy(pick)
                                }
                            }
                            if (changing) {
                                val today = (load.prices[pick.id] ?: StorePrice(pick.valueCents)).shown
                                PlanChangeDialog(cups, today, colors, onDismiss = { changing = false }) {
                                    changing = false
                                    session.buy(pick, replacing = plan)
                                }
                            }
                        }
                    }
                }
                if (moveOffer != null) {
                    Column(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(CoffeeMetrics.CardCorner)).background(colors.plate).padding(DesignSpacing.Space16),
                        verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8),
                    ) {
                        Text(stringResource(Res.string.ymix_store_move_coffee_body), style = TextStyle(fontSize = 14.sp, color = colors.ink))
                        StoreButton(stringResource(Res.string.ymix_store_move_coffee), DesignColors.Accent, DesignColors.OnAccent, enabled = !confirming) { ymix.purchases?.moveHere() }
                    }
                }
                StoreStatus(confirming, session.outcome)
                Text(
                    stringResource(Res.string.ymix_shop_small_print),
                    style = TextStyle(fontSize = 12.sp, lineHeight = 18.sp, color = DesignColors.InkSoft, textAlign = TextAlign.Center),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
    StoreAppDialog(session, billing)
    if (showAccount) {
        YmusicAccountDialog(accounts, graph.logger, closeOnSignIn = true, startOnEmail = accountOnEmail, purchases = ymix.purchases) {
            showAccount = false
            accountOnEmail = false
        }
    }
}

internal const val COFFEE_PREFIX = "coffee"

@Composable
internal fun CoffeeHeader(colors: CoffeeColors) {
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(DesignSpacing.Space8)) {
        Box(Modifier.size(CoffeeMetrics.Plate).clip(CircleShape).background(colors.plate), contentAlignment = Alignment.Center) {
            Icon(Icons.Outlined.LocalCafe, null, Modifier.size(CoffeeMetrics.PlateIcon), tint = colors.line)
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

/** The Monthly tab's top block: the monthly coffee this phone's Google account has, and Google Play's page of it. */
@Composable
private fun CoffeePlan(plan: MonthlyCoffee, colors: CoffeeColors, onManage: () -> Unit) {
    val shape = RoundedCornerShape(CoffeeMetrics.CardCorner)
    Column(
        Modifier.fillMaxWidth().clip(shape).background(DesignColors.SettingsCard).border(1.dp, DesignColors.Divider, shape)
            .padding(horizontal = DesignSpacing.Space16 - DesignSpacing.Space2, vertical = DesignSpacing.Space8 + DesignSpacing.Space4),
        verticalArrangement = Arrangement.spacedBy(CoffeeMetrics.CardGap),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8 + DesignSpacing.Space4)) {
            Box(Modifier.size(CoffeeMetrics.ThanksCardPlate).clip(CircleShape).background(colors.plate), contentAlignment = Alignment.Center) {
                Icon(Icons.Outlined.LocalCafe, null, Modifier.size(CoffeeMetrics.ThanksCardIcon), tint = colors.line)
            }
            Text(
                pluralStringResource(Res.plurals.ymix_coffee_monthly_count, plan.coffees, plan.coffees),
                style = TextStyle(fontSize = 16.sp, lineHeight = 20.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong),
            )
        }
        ManageInPlayButton(colors, onManage)
    }
}

/** An outlined pill that opens Google Play's page of a monthly coffee. */
@Composable
private fun ManageInPlayButton(colors: CoffeeColors, onClick: () -> Unit) {
    val shape = RoundedCornerShape(50)
    Row(
        Modifier.fillMaxWidth().heightIn(min = CoffeeMetrics.ManageHeight).clip(shape).background(DesignColors.Surface)
            .border(CoffeeMetrics.Outline, colors.line, shape).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = DesignSpacing.Space16),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space8, Alignment.CenterHorizontally),
    ) {
        Text(
            stringResource(Res.string.ymix_coffee_manage),
            style = TextStyle(fontSize = 15.sp, fontWeight = FontWeight.Bold, color = colors.ink),
            maxLines = 1,
            autoSize = TextAutoSize.StepBased(minFontSize = 12.sp, maxFontSize = 15.sp),
        )
        Icon(Icons.AutoMirrored.Outlined.OpenInNew, null, Modifier.size(CoffeeMetrics.ManageIcon), tint = colors.ink)
    }
}

/** The confirmation before a monthly coffee takes the place of the phone's current one: [today] is charged at once. */
@Composable
private fun PlanChangeDialog(coffees: Int, today: String, colors: CoffeeColors, onDismiss: () -> Unit, onContinue: () -> Unit) {
    ElevatedBarDialog(
        title = pluralStringResource(Res.plurals.ymix_coffee_change_title, coffees, coffees),
        onDismiss = onDismiss,
        canScrollBackward = false,
        canScrollForward = false,
        maxWidth = 420.dp,
        buttons = {
            DialogSecondaryButton(stringResource(Res.string.dialog_cancel), onClick = onDismiss)
            TextButton(onClick = onContinue) { Text(stringResource(Res.string.feedback_continue), color = colors.ink) }
        },
    ) {
        Text(
            stringResource(Res.string.ymix_coffee_change_body, today),
            style = TextStyle(fontSize = 15.sp, lineHeight = 22.sp, color = DesignColors.Ink),
            modifier = Modifier.fillMaxWidth().padding(horizontal = DesignSpacing.DialogRowHorizontal, vertical = DesignSpacing.Space16),
        )
    }
}

/**
 * The coffees two to a row, an odd first one across the row, every card as tall as the tallest (a monthly ticket line may
 * wrap): the cups, Play's price, and the tickets each comes with; [yourPlan]'s card is tagged as the phone's monthly coffee.
 */
@Composable
internal fun CoffeeGrid(
    coffees: List<YmixProduct>,
    prices: Map<String, StorePrice>,
    chosen: String?,
    yourPlan: String?,
    monthly: Boolean,
    colors: CoffeeColors,
    onChoose: (YmixProduct) -> Unit,
) {
    Layout(
        content = {
            coffees.forEach { coffee ->
                val price = prices[coffee.id]?.shown?.let { if (monthly) stringResource(Res.string.ymix_store_per_month, it) else it }
                CoffeeCard(coffee, price, monthly, selected = coffee.id == chosen, yourPlan = coffee.id == yourPlan, colors) { onChoose(coffee) }
            }
        },
        modifier = Modifier.selectableGroup(),
    ) { cards, constraints ->
        val gap = CoffeeMetrics.CardGap.roundToPx()
        val width = constraints.maxWidth
        val halfWidth = (width - gap) / 2
        val firstAcross = cards.size % 2 == 1
        val widths = cards.indices.map { index -> if (firstAcross && index == 0) width else halfWidth }
        val cardHeight = cards.indices.maxOfOrNull { index -> cards[index].minIntrinsicHeight(widths[index]) }
            ?.coerceAtLeast(CoffeeMetrics.CardHeight.roundToPx()) ?: 0
        val placed = cards.mapIndexed { index, card -> card.measure(Constraints.fixed(widths[index], cardHeight)) }
        val rows = (cards.size + 1) / 2
        layout(width, rows * cardHeight + (rows - 1).coerceAtLeast(0) * gap) {
            placed.forEachIndexed { index, card ->
                val slot = if (firstAcross) index + 1 else index
                val column = if (firstAcross && index == 0) 0 else slot % 2
                card.placeRelative(column * (halfWidth + gap), slot / 2 * (cardHeight + gap))
            }
        }
    }
}

/** [yourPlan]'s tag straddles the card's top edge, so the ripple is drawn inside the clip and the tag outside it. */
@Composable
private fun CoffeeCard(coffee: YmixProduct, price: String?, monthly: Boolean, selected: Boolean, yourPlan: Boolean, colors: CoffeeColors, onClick: () -> Unit) {
    val shape = RoundedCornerShape(CoffeeMetrics.CardCorner)
    val interactions = remember { MutableInteractionSource() }
    Box(Modifier.selectable(selected = selected, interactionSource = interactions, indication = null, role = Role.RadioButton, onClick = onClick)) {
        CoffeeCardBody(
            coffee,
            price,
            monthly,
            colors,
            Modifier.fillMaxSize().clip(shape)
                .background(if (selected) colors.chosen else DesignColors.SettingsCard)
                .border(if (selected) 2.dp else 1.dp, if (selected) colors.line else DesignColors.Divider, shape)
                .indication(interactions, LocalIndication.current),
        )
        if (yourPlan) {
            Box(
                Modifier.align(Alignment.TopEnd).padding(end = DesignSpacing.Space8 + DesignSpacing.Space4).offset(y = -CoffeeMetrics.PlanTagHeight / 2)
                    .height(CoffeeMetrics.PlanTagHeight).clip(CircleShape).background(DesignColors.Surface)
                    .border(CoffeeMetrics.Outline, colors.line, CircleShape).padding(horizontal = DesignSpacing.Space8),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    stringResource(Res.string.ymix_coffee_your_plan),
                    style = TextStyle(fontSize = 11.sp, lineHeight = 14.sp, fontWeight = FontWeight.ExtraBold, color = colors.ink),
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
private fun CoffeeCardBody(coffee: YmixProduct, price: String?, monthly: Boolean, colors: CoffeeColors, modifier: Modifier) {
    val cups = coffeeCount(coffee.id) ?: 1
    val tickets = formatCount(coffee.tickets)
    Column(modifier.padding(horizontal = DesignSpacing.Space16 - DesignSpacing.Space2, vertical = DesignSpacing.Space8 + DesignSpacing.Space4)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(DesignSpacing.Space4 + DesignSpacing.Space2)) {
            Icon(Icons.Outlined.LocalCafe, null, Modifier.size(CoffeeMetrics.CardIcon), tint = colors.ink)
            Text(
                pluralStringResource(Res.plurals.ymix_coffee_count, cups, cups),
                style = TextStyle(fontSize = 13.sp, lineHeight = 16.sp, fontWeight = FontWeight.Bold, color = colors.ink),
                maxLines = 1,
            )
        }
        Spacer(Modifier.weight(1f).heightIn(min = DesignSpacing.Space4))
        Text(
            price.orEmpty(),
            style = TextStyle(fontSize = 20.sp, lineHeight = 24.sp, fontWeight = FontWeight.ExtraBold, color = DesignColors.InkStrong),
            maxLines = 1,
            autoSize = TextAutoSize.StepBased(minFontSize = 14.sp, maxFontSize = 20.sp),
        )
        Spacer(Modifier.weight(1f).heightIn(min = DesignSpacing.Space4))
        Text(
            if (monthly) {
                pluralStringResource(Res.plurals.ymix_coffee_tickets_monthly, coffee.tickets, tickets)
            } else {
                pluralStringResource(Res.plurals.ymix_coffee_tickets, coffee.tickets, tickets)
            },
            style = TextStyle(fontSize = 12.sp, lineHeight = 15.sp, fontWeight = FontWeight.SemiBold, color = colors.ink),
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
    val colors = rememberCoffeeColors()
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
                Modifier.size(CoffeeMetrics.ThanksPlate).clip(CircleShape).background(if (coffees != null) colors.plate else YmixAccentSoft),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    if (coffees != null) Icons.Outlined.LocalCafe else Icons.Outlined.ConfirmationNumber,
                    null,
                    Modifier.size(CoffeeMetrics.ThanksPlateIcon),
                    tint = if (coffees != null) colors.line else YmixAccent,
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
