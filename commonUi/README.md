# `:commonUi`

Module detail for the one-line summary in the root [`AGENTS.md`](../AGENTS.md) — read this before working inside the module.

The shared Compose Multiplatform app UI (jvm + android; iOS later).

- **Screens** — drawer navigation (Discover/YT Music/Library/Downloads/Settings); Discover feed tabs + search
  (live suggestions, paged results) over `:dynamic-engine`'s `yt` task methods; LibraryScreen over `:media-store`
  flows; the persistent mini-player + full Now Playing (transport, sleep timer, capability selectors, queue).

- **Now Playing layouts** — a tall window stacks video, controls and queue; a wide one puts the queue in a side
  pane, but only from `SideBySideMinWidth`, below which the pane would out-size the video and the layout stacks
  (video height capped so the list stays usable).

- **Navigation shell** — phones use the drawer and the bottom mini-player. Windows at least 750dp wide and 480dp tall
  use `AppRail` (`Rail.kt`) instead: a left rail carrying the same sections and the mini-player, which hosts the shared
  video surface in its art tile. The expanded rail always sits beside the content (expanding moves it over) and starts
  open on desktop windows from 1200dp; touch windows start collapsed. The user's toggle is saved
  (`AppSettings.railExpanded`) and wins over that default at every start, until the window crosses 1200dp, which
  hands it back to the width for the session; the drawer layout never touches it. A TV expands it while it holds focus. Now Playing and Search are the same screens on every size.
  Width-based layout reads `railStableWidth`, so expanding resizes cards without changing a column count.

- **Screen-owned app bar** — a section screen with a mode of its own swaps the shell's app bar through
  `ReplaceAppBar` (`AppBarSlot` in `AppBars.kt`); the shell draws the replacement in the same elevated bar and
  restores its own when the call leaves composition. First user: the Download manager's multi-select (long press
  or ⋮ → Select; X · "N selected" · Select all · Pause · Resume · Cancel · ⋮ Remove from list / Remove from disk;
  Cancel asks first and stops only the unfinished ones: queued, running or paused).

- **Multi-select** — `MultiSelection.kt` holds the shared selection state (Select all remembers what it replaced,
  Back ends it, focus returns to the item that started it once removed items have left the list, never after
  navigating away), the item gesture, the checkbox in the ⋮ slot, the bar's
  start and the batch Remove from disk dialog. The Download manager's bar replaces the app bar; the Library's Songs
  tab replaces its tab row instead (X · "N selected" · Select all · Add to playlist · Remove from disk · ⋮ Play /
  Queue next / Queue last) and holds the Library on that tab: no swipe, no tab switch until it ends. An opened user
  playlist does the same through the Library's tab-row `AppBarSlot` (X · "N selected" · Select all · Remove from
  playlist · Remove from disk · Add to playlist · ⋮ Play / Queue next / Queue last); Remove from playlist asks first ("Remove N songs from playlist?"), the rest reuse the Songs tab's dialogs.

- **SponsorBlock seam** — `ymusic.ui.sponsorblock`: `SponsorBlockApi` + `MockSponsorBlockApi` +
  SQLite cache/whitelist (`SponsorBlockStore`) + `SponsorBlockService` + `SponsorBlockCoordinator`
  (queue videoId → `Player.setSkipSegments`). The mock returns a 0–10s intro and a 60–75s mid-roll;
  swap `AppGraph`'s `sponsorBlockApi` for the real `/sponsorBlock/getSkipSegments` client when that
  lands. Enable is `AppSettings.sponsorBlockEnabled` (Settings row); per-video whitelist is the Now
  Playing toggle (hidden when there are no segments). Seek bars draw the ranges on `SlimSeekBar`.

- **AppGraph** — shells construct `AppGraph` (engines + `Player` facade + optional mediaStore/scan callback + the
  platform `playerSurface(modifier)` composable, which hosts the one shared video container the shell handed the
  engines) — nothing platform-specific in common. Desktop YouTube sign-in is a shell screen (`cookieSignIn`: QR /
  DevTools paste in `:desktopApp`). Mobile exposes Settings → Link devices (`exportSessionCookies` + `scanQrCode`
  + `confirmDeviceOwner`) so the phone can confirm a matching code, unlock, encrypt the jar, and POST it to that
  inbox. The desktop deletes the inbox as soon as it receives the payload.

- **Outside links** — shells hand every url they are opened with to `IncomingLinks.open` (Android VIEW intents for
  youtube.com / youtu.be / ymusic.io / ymusicapp.com / `ymusic://`; desktop macOS + iOS `ymusic://` only — no
  universal links, and Windows/Linux have no protocol registration or single-instance hand-off yet). `AppRoot`
  drains it and asks the engine (`resolveLink` → engine-js `yt/resolve-link`, which owns every YouTube url shape and
  the handle → channel lookup) what it opens: a video plays with its radio (or the link's playlist) in Now Playing,
  a playlist/channel/music page lands on Discover's stack, a search runs there.

- **PlaybackCoordinator** — play actions + display metadata for queue items. Play-now starts the video's
  radio and a playlist page's Play continues past the loaded page, both as a `NextQueueSource` (the engine's
  `yt/queue` = /next playlist panel; a video with no radio gets its related videos and stops).
  Watch-time ranking (Library Recent play / Top tracks, Discover Top tracks) lives in
  `PlayHistoryStore` (its own SQLite file), not `:media-store`.

- **ymix** (`YmixScreen.kt`, `YmixLive.kt`) — the drawer section when remote config names a ymix service
  (`features.ymixUrl`), it last said ymix is on and remote config names a leaf (`YmixRoom.enabled`, asked at start).
  Everything ymix runs on is one `YmixServices` (`YmixServices.kt`: the account, the room, the store, Play purchases,
  Claim Premium, live mode, the votes) at that url: `AppGraph.ymix`, built from the cached config at start, rebuilt
  when the url changes (the old one closed: live mode stopped, its jobs and socket gone) and null while there is none;
  `-PuseLocalServerIp` puts the dev ymix server in its place (`devYmixUrl`, its own only leaf). The screens take the
  services and are keyed on them.
  The watched room (`YmixServices.room`, `:ymix`), joined while the screen is on screen (the app started) or the player
  follows it (`YmixLive.holdOnScreen`) and left 60 s after neither, so a quick trip away keeps its socket. Opening it plays nothing: the current track's thumbnail and a play
  button join the room; while following, the picture is three layers: the thumbnail blurred and dimmed as Now
  Playing's audio-only backdrop is; `YmixAmbience` added over it (a Windows Media Player "Ambience"-style feedback
  tunnel: the last frame zoomed, turned and faded toward the preset's colour, the waveform being heard
  (`Player.pcmWave`) drawn as rings, bass hits kicking the zoom, colours from the thumbnail (`thumbnailPalette`), a
  random preset every 24 s, drawn at 320 px wide only while playing and on screen); the sharp thumbnail centred on
  top. Then the listener count and an unseekable progress; no LIVE
  badge anywhere, ymix itself means live. The layout follows the F mockups by window size (`ymixLayout`): phone
  portrait is one scroll, the radio card (what's next under it) then Ranking | Chat tabs that
  pin under the app bar, each tab keeping its scroll position;
  a short wide window (lower than 600dp, any width) has one bar with the room, the tabs and the account, the
  phone's radio card on the left (40%) and the list with a floating Nominate on the right (60%); from 890dp (710dp
  for a window wider than tall) a player column sits beside Ranking | Chat tabs, from 1500dp beside both panels. Then what plays next (a lock and UP NEXT,
  once locked in; until then the #1 song's card says LEADING · LOCKS IN), everyone reads the chat, a Premium account writes (`canChat`), for the rest the
  "Join the chat" bar (Get tickets, or Sign in) takes the composer's place, and a muted account gets a dimmed line; an own
  message's menu deletes it; each author shows by
  nickname, their donor badge (`BadgeChip`, `YmixBadges.kt`) beside it and the avatar in the badge's colour. Tickets, rows ending in a vote box (an outlined up chevron over the
  live count; solid once the account's tickets are on it, grey with the minutes left on cooldown; the rank is the chart
  position): a tap puts one ticket on the song, again and again; a long press, a right click or the context-menu key
  (Shift+F10) opens `VoteSheet` (`YmixVoteSheet.kt`: a bottom sheet on touch, a dialog otherwise) with a slider from 1
  to the tickets held and "Vote N tickets"; each tap sends its own vote at once and slides the run's "+N" in ("+1",
  "+2", … while taps come before the count is back; `YmixVotes.cast`, `VoteRun`: one `YmixServices.votes` per service,
  so this screen's ranking and Now Playing's show the same "+N" and hold their order together (a vote from the search
  page holds no order: `SendVote.holdsOrder`), each place's `YmixVoting` keeping its own dialogs), the count kept at least the room's
  plus the tickets on their way (`onFlyCount`), then the count slides in once all are answered, the search page (only 2–10 min results; a chart song shows "#rank in <room>" and its count
  live, the others their count or cooldown from `YmixRoom.watch` on the first 30 results while the page is open; Vote
  checks the video with engine `yt/videoMeta` + `YmixFilter` when the room lacks it (`known` false, or a vote refused
  `meta_required`: then sent again once, from a ranking too) and shows a refusal on the row, red, before anything
  is sent, then votes with the claim; the "#rank" toast waits up to 2 s for the vote to show in the chart, else none).
  The screen tells the room what it shows (`YmixRoom.view`), while the app is STARTED: the chart while a ranking list
  or the search page (its results show their rank) is on screen (counted by `RankingOnScreen`), the chat while a chat
  list is (counted by `ChatOnScreen`); both off when the screen leaves or the app stops, a one-time "tap +1 · hold to choose how many" hint (`AppSettings.ymixVoteHintShown`), the room list, the
  out-of-tickets dialog, the ticket shop (`YmixStoreDialog`, Get more: the service's `tickets` bundles drawn as ticket
  stubs with Play's prices and a Buy each, and the balance; without `StoreBilling`,
  on desktop, only a dialog saying to buy in the Android app; iOS offers no purchase for now, `AppGraph.offersYmixShop`
  false: no Get more / Get tickets, no coffee), and the account / vote-captcha dialogs.
  The account page (PB-account) shows the nickname with a pencil (Edit nickname: `NicknameDialog`, the length in code
  points, the service's refusal, the date it may change again; it opens by itself once after a moderator
  reset), then the private `@username` and the donor badge (`BadgeChip`, its full name); an account that bought nothing
  sees what makes it Premium (`PremiumLine`) instead. No Premium tag there: Premium shows only in the drawer.
  Signed out the account opens on its start page (`StartPage`: Create account or Sign in under a decorative ranking, left out
  where there is little height; no keyboard yet); the sign-in page keeps Create account in its top bar.
  Sign-up asks for the nickname first, then the private username. Every account field has its `FieldKind` (its keyboard
  and what a password manager is told); going back from a form cancels its autofill, so only one that went through is
  offered for saving. **Buy me a coffee** (`YmixCoffee.kt`, Android's drawer
  `AppSection.Coffee`, key `donate`, listed by `coffeeListed`: a ymix service and `AppGraph.storeBilling`) is the coffee page: One-time / Monthly, the service's `coffee` products (consumables `coffee_N`,
  subscriptions `coffee_monthly_N`, N = coffees, read from the id) with Play's prices and their tickets ("each month"
  on a monthly card; two cards to a row, all as tall as the tallest), bought through `YmixPurchases`. It follows the theme
  accent (CF2): the cup's plate is `primaryContainer`, a picked card `YmixAccentSoft`, the Buy button the accent, and
  lines and text the accent moved toward black (light) or white (dark) only as far as 3:1 / 4.5:1 needs on those grounds
  (`readableOn`, `Theme.kt`); a credited coffee turns it into the thank-you (`PurchaseThanksBody`, PB-thanks-*: thanks by
  nickname, the tickets, "You're Premium now" when it made the account Premium, the donor badge when it awarded one). Desktop and iOS don't list it.
  The Monthly tab shows the phone's monthly coffee (`YmixPurchases.monthly`, from Play's owned purchases) with "Manage in
  Google Play" (`StoreBilling.subscriptionPage`), tags its card "Your plan" and opens on it with Buy disabled; buying
  another plan confirms first and posts `replaces` (the old token, kept in `AppSettings.ymixCoffeeChanges` until the post
  lands, then in `ymixReplacedCoffees` while Play still lists it). With `purchases` (Android) the account page thanks
  for that monthly coffee under the badge when it was bought for the signed-in account (its `obfuscatedAccountId`), and
  an active monthly coffee's Purchases row leads to its Play page. Its own app bar
  rides `ReplaceAppBar`. Brand ink is a darker accessible green (#13803B light, #4ADE80 dark) with #1DB954 only for
  the progress fill. `YmixLive` is the player's live mode: the queue `ymix:<room>` at the live position, kept
  there by `YmixLiveSync` (below), pause = "Back to live", any other queue leaves; `LocalLiveLocked` disables seek and skip (`YmixLive.following` also locks them in the
  media sessions, the Android widget and headset clicks, and the desktop shortcuts; it also sets the player's
  `rateLocked` (speed 1), `orderLocked` (no repeat or shuffle, the saved modes kept; the Android session stops
  offering them) and `queueLocked` (only the room queues: Queue next / last show disabled in every item menu, the
  selection bar's and the share chooser's, the player drops any other add, move or remove, and the Android session
  stops offering queue edits; Now Playing lists the room's ranking in place of the queue)), and every seek bar
  (Now Playing, the video overlay, the desktop bar, the mini player's line) shows the track in ymix green with no
  thumb and `YmixLiveTag` (the dot and the mark) in the duration's place; the mini player's artist line starts with it. The drawer and rail draw the section's label as
  the mark (`YmixMark`), as the screen's app bar does.
  `YmixLiveSync` is the live sync without the player: the drift, read from the position reports (the furthest of the
  last 8, counted once the position moves), how long this device's loads and seeks take (the median of the last 5 of
  each kind; every jump aims that far ahead of live), and what a drift is worth. "Worth a seek" is a drift past 1 s
  (0.5 s while silent), past the seek's own latency and past how much that latency varies, 5 s at most:
  - up to 0.1 s: nothing. Not worth a seek, or waiting for one: 3 % faster or slower until back (5 % past 1 s;
    `Player.setRateNudge`, the pitch kept, nothing cut), faster only with 3 s buffered ahead.
  - worth a seek, up to 5 s: a seek when live is buffered with 2 s to spare; until then it plays on, nudged.
  - past 5 s: a seek even when live is not buffered, muted until it plays, then faded in; also out of a stall.
  - seeks into a playing track keep 8 s apart, then 16, 32, up to 120 s as they repeat; a calm minute resets that.
  - silent moments (a load, the start of a track, back from a pause): up to two muted seeks, then the fade in.
  - the last 10 s of a track (3 s past 5 s of drift): no seek. A `now` that comes while the player plays its own last
    5 s is followed by the queued next when they end.
  Every load, seek, landing, speed change and wait is one `ymix sync:` line in the app log.
  The store (`YmixStoreDialog.kt`, Store.dc.html) opens from the tickets line's "Get more", the out-of-tickets
  dialog's "Get tickets" and the chat's "Get tickets" (signed out: the account dialog). With
  `AppGraph.storeBilling` (Android) it lists the service's ticket packs that Play prices, with a buy button,
  outcomes (pending / a worded refusal), and a credited purchase turns it into the same thank-you, with the "add an
  email" nudge on an account without a verified email; without (desktop, iOS) it lists them unpriced and says to buy in
  the Android app signed in as the same account. Purchases finishing while the store is closed are said in the snackbar.
  Purchases go through the Support Development app: until it answers (missing, too old or turned off, all one state)
  Get tickets and Buy me a coffee open only `SupportAppDialog`, which says to install or update it and leads to its Play
  page; the shop or the coffee page appears once the app answers.
  **Claim Premium** (`SupporterClaim.kt`, hosted by `App`): with that app installed, its Play license unclaimed at the
  service (`POST /v1/legacy/check`), a prompt offers to claim Premium for the ymusic account, once one is signed in
  (`/v1/legacy/claim`, then the same thank-you). With the app installed but too old to answer for its license, the
  prompt asks to update it on Google Play first, and the claim prompt follows once the updated app answers. "Not now"
  moves the offer to the account page; the answer is kept in `AppSettings.ymixSupporterClaim` until the app is
  uninstalled.

- **Play again** (legacy "Rewind playlist") — every queue a `Player.setQueue` makes is a session keyed by
  `QueueState.queueId`. `PlayAgainRecorder` (one per `AppGraph`, started when `playHistory` is set)
  writes it to `PlayAgainStore` (the `play_again` table in the play-history DB, newest 50) when it starts,
  when its items or current item change, on pause, every 30s while playing, and when it is replaced.
  A ymix live queue (id `ymix:<room>`) is never recorded, judged by the recorded queue's own id.
  `PlayAgainScreen` shows each session as a card (current item, a strip of the queue around it, Resume). A tap calls `PlaybackCoordinator.playAgain`, which restores the queue
  under the same id. Like legacy, it resumes mid-item only when ≥5 min remain; otherwise the item restarts.
  A playlist queue's `QueueSource.resumeToken` (the `NextQueueSource` step: radio, playlist position or continuation) is saved with the
  session, so a resumed playlist keeps loading from where it had reached.

- **Playlist transfer** (`PlaylistTransfer.kt`) — the Playlists tab's ⋮ menu: Import from device (shell
  `DevicePlaylistSource`; Android reads MediaStore playlists and keeps only members matching a Library item, merged
  by name), Back up (`createDocument` → a `ymusic.playlists` v1 JSON of every user playlist's codes) and Restore
  (`openDocument` → Merge by name or Replace all, via `BetterMediaStore.restorePlaylists`). Smart playlists are
  never included. Each action hides when its `AppGraph` seam is null.

- **Loading more** — every Show more / Load more / more replies and its Retry goes through `LoadMoreFocus`
  (`LoadMoreFocus.kt`): activating it focuses the spinner (`LoadingMoreIndicator`, read as "Loading"), and when the
  page settles focus moves to the first new item, else to the control that is back, else to the last item. A collapsed
  section's Show more (N) focuses the first revealed item; Show less keeps focus on the (keyed) toggle.

- **Thumbnails** — render through `:image-loader` (`LocalImageLoader` provided from `AppGraph.imageLoader`; null
  keeps placeholder boxes).

- **Localization** — **localized** via compose-resources: every user-facing string lives in
  `commonMain/composeResources/values*/strings.xml` (en base + ~50 locales — add every new key to ALL `values-*` files; plurals + `%1$s` args; brand marks
  untranslated by omission — missing keys fall back to base) — never hardcode UI text (dev-only CatalogueScreen
  exempt).
  - The `AppSettings.uiLanguage` setting drives `applyUiLocale` (expect/actual; JVM/Android set the default locale,
    iOS = next launch).
  - `App` rebuilds under `key(tag)` with `LocalLayoutDirection` derived from the effective locale (RTL mirrors the
    whole UI).
  - `SettingsScreen` hosts the picker.
  - Visual check: `:desktopApp:jvmTest` LocaleSnapshotTest renders en/vi/ar PNGs.
