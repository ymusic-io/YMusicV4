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
  DevTools paste in `:desktopApp`). Mobile exposes Settings → Accounts → Link devices (`exportSessionCookies` +
  `scanQrCode` + `confirmDeviceOwner`) so the phone can confirm a matching code, unlock, encrypt the jar, and POST it
  to that inbox. The desktop deletes the inbox as soon as it receives the payload.

- **Settings › Accounts** (`SettingsAccounts.kt`) — one group for both accounts and the scanner. The YouTube row
  (hidden in a guest launch) shows the avatar, channel name and email or handle and opens Discover's Library tab;
  signed out it carries a Sign in pill and opens the shell's YouTube sign-in. The ymusic row (hidden while the ymix
  service says ymix is off) shows the nickname and badge and opens `YmusicAccountDialog`, signed out or in. Link
  devices (where the shell has a scanner) opens the camera at once and the QR decides what follows (`parseLinkQr`):
  `ymusic-link:2:` sends the YouTube session as above, `ymusic-account:1:` signs the other device in to the ymusic
  account. Which account the phone must be signed in to is asked after the scan.

- **ymusic QR sign-in** (`AccountLink.kt`, `YmusicQrSignIn.kt`) — Android TV only (where `AppGraph.api` exists):
  the TV's ymusic sign-in page shows the QR beside the form ("Or sign in here"), two panes on the whole screen at most
  880dp wide, focus on Back so no keyboard comes up. While the page is open a relay slot is open and the QR shows
  `ymusic-account:1:<slot>|k=<key>|i=<installId>|p=<platform>|n=<device name, base64url>` with the same matching
  code as the YouTube QR (`DeviceLinkQrPanel`, shared with the shell's YouTube QR screen). Phones, tablets, iOS and
  desktop sign in with the form alone. The phone's Link devices
  confirm dialog names the device (`AppGraph.deviceName`: the model on Android, the host name on desktop; made one
  line of at most 40 code points before it goes into the QR, the service's rule) and the
  phone's nickname; Confirm asks for the device-owner unlock (`confirmDeviceOwner`, as the YouTube link does; a
  cancelled unlock sends nothing), then asks the account service for a session for that device
  (`YmusicAccounts.createDeviceSession`; its `too_many`, 10 an hour per account, has its own sentence) and puts
  `{"token":…}` in the slot under the QR's key. The waiting device
  polls, signs in with it (`signInWithToken`) and closes the slot. The phone's own token goes nowhere new and the
  relay sees ciphertext only; a session that could not be delivered is ended.

- **Outside links** — shells hand every url they are opened with to `IncomingLinks.open` (Android VIEW intents for
  youtube.com / youtu.be / ymusic.io / ymusicapp.com / `ymusic://`; desktop macOS + iOS `ymusic://` only — no
  universal links, and Windows/Linux have no protocol registration or single-instance hand-off yet). `AppRoot`
  drains it and asks the engine (`resolveLink` → engine-js `yt/resolve-link`, which owns every YouTube url shape and
  the handle → channel lookup) what it opens: a video plays with its radio (or the link's playlist) in Now Playing,
  a playlist/channel/music page lands on Discover's stack, a search runs there.

- **PlaybackCoordinator** — play actions + display metadata for queue items. Play-now starts the video's
  radio and a playlist page's Play continues past the loaded page, both as a `NextQueueSource` (the engine's
  `yt/queue` = /next playlist panel; a video with no radio gets its related videos and stops). Play-now on the
  video playing now (Start radio from Now Playing) keeps it playing: `Player.setQueueAround` replaces only the rest
  of the queue.
  Watch-time ranking (Library Recent play / Top tracks, Discover Top tracks) lives in
  `PlayHistoryStore` (its own SQLite file), not `:media-store`.

- **ymix** (`YmixScreen.kt`, `YmixLive.kt`) — the drawer section (the station list and a station's screen, below)
  when remote config names a ymix service (`features.ymixUrl`), it last said ymix is on and remote config names a leaf
  (`YmixRoom.enabled`, asked at start); `YmixScreen.kt` holds what the station screen and Now Playing share (the votes,
  the chat, the room's statuses).
  Everything ymix runs on is one `YmixServices` (`YmixServices.kt`: the account, the played room and the station
  preview, the store, Play purchases, Claim Premium, live mode, the votes) at that url: `AppGraph.ymix`, built from the cached config at start, rebuilt
  when the url changes (the old one closed: live mode stopped, its jobs and socket gone) and null while there is none;
  `-PuseLocalServerIp` puts the dev ymix server in its place (`devYmixUrl`, its own only leaf). The screens take the
  services and are keyed on them.
  The watched room (`YmixServices.room`, `:ymix`), joined while a station screen shows it (the app started) or the
  player follows it (`YmixLive.holdOnScreen`) and left 60 s after neither, so a quick trip away keeps its socket. While
  following, the radio art's picture is three layers: the thumbnail blurred and dimmed as Now
  Playing's audio-only backdrop is; `YmixAmbience` added over it (a Windows Media Player "Ambience"-style feedback
  tunnel: the last frame zoomed, turned and faded toward the preset's colour, the waveform being heard
  (`Player.pcmWave`) drawn as rings, bass hits kicking the zoom, colours from the thumbnail (`thumbnailPalette`), a
  random preset every 24 s, drawn at 320 px wide only while playing and on screen); the sharp thumbnail centred on
  top. Then the listener count and an unseekable progress; no LIVE badge anywhere, ymix itself means live. Everyone
  reads the chat, a Premium account writes (`canChat`), for the rest the
  "Join the chat" bar (Get tickets, or Sign in) takes the composer's place, and a muted account gets a dimmed line; an own
  message's menu deletes it; each author shows by
  nickname, their donor badge (`BadgeChip`, `YmixBadges.kt`) beside it and the avatar in the badge's colour. A ranking's
  rows end in a vote box (an outlined up chevron over the
  live count; solid once the account's tickets are on it, grey with the minutes left on cooldown; the rank is the chart
  position): a tap puts one ticket on the song, again and again; a long press, a right click or the context-menu key
  (Shift+F10) opens `VoteSheet` (`YmixVoteSheet.kt`: a bottom sheet on touch, a dialog otherwise) with a slider from 1
  to the tickets held and "Vote N tickets"; each tap sends its own vote at once and slides the run's "+N" in ("+1",
  "+2", … while taps come before the count is back; `YmixVotes.cast`, `VoteRun`: one `YmixServices.votes` per service,
  so every ranking shows the same "+N" and holds its order together, each place's `YmixVoting` keeping its own
  dialogs), the count kept at least the room's plus the tickets on their way (`onFlyCount`), then the count slides in
  once all are answered. A vote checks the video with engine `yt/videoMeta` + `YmixFilter` when the room lacks it
  (`known` false, or a vote refused `meta_required`: then sent again once) and sends nothing on a refusal the filter
  answers. Each place draws a one-time "tap +1 · hold to choose how many" hint (`AppSettings.ymixVoteHintShown`), the
  out-of-tickets dialog, the ticket shop (`YmixStoreDialog`: the service's `tickets` bundles drawn as ticket
  stubs with Play's prices and a Buy each, and the balance; without `StoreBilling`,
  on desktop, only a dialog saying to buy in the Android app; iOS offers no purchase for now, `AppGraph.offersYmixShop`
  false: no Get tickets, no coffee), and the account / vote-captcha dialogs.
  The account page (PB-account) shows the nickname with a pencil (Edit nickname: `NicknameDialog`, the length in code
  points, the service's refusal, the date it may change again; it opens by itself once after a moderator
  reset), then the private `@username` and the donor badge (`BadgeChip`, its full name); an account that bought nothing
  sees what makes it Premium (`PremiumLine`) instead. No Premium tag there: Premium shows only in the drawer.
  Signed out the account opens on its start page (`StartPage`: Create account or Sign in under a decorative station list, left out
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
  there by `YmixLiveSync` (below), the room counting this listener (`YmixRoom.listen`) only while following,
  pause = "Back to live", any other queue leaves; `LocalLiveLocked` disables seek and skip (`YmixLive.following` also locks them in the
  media sessions, the Android widget and headset clicks, and the desktop shortcuts; it also sets the player's
  `rateLocked` (speed 1), `orderLock` (no shuffle, a station's playlist looping and a voting room's queue once through, the saved modes kept; the
  Android session stops offering them) and `queueLocked` (only the room queues: Queue next / last are left out of every item menu, the
  selection bar's and the share chooser's, the player drops any other add, move or remove, and the Android session
  stops offering queue edits; Now Playing lists a voting room's ranking in place of the queue)), and every seek bar
  (Now Playing, the video overlay, the desktop bar, the mini player's line) shows the track in ymix green with no
  thumb and `YmixLiveTag` (the dot and the mark) in the duration's place; the mini player's artist line starts with it. The drawer and rail draw the section's label as
  the mark (`YmixMark`), as the screen's app bar does.
  `YmixLiveSync` is the live sync without the player: the drift, read from the position reports (the furthest of the
  last 8, counted once the position moves), how long this device's loads and seeks take (the median of the last 5 of
  each kind; every jump aims that far ahead of live; a load made while the player has no YouTube media ready is not
  counted, since it also starts the engine's session and takes seconds longer than any later one), and what a drift
  is worth. "Worth a seek" is a drift past 1 s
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
  The store (`YmixStoreDialog.kt`, Store.dc.html) opens from the out-of-tickets dialog's "Get tickets"
  and the chat's "Get tickets" (signed out: the account dialog). With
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

- **ymix stations, listener side** (`YmixStationsScreen.kt`, `YmixStationScreen.kt`) — the station list, search, and a
  station's screen (`StationScreen`). The list's filters (sort, opening on Recommended, country, My stations, wrapping) are the grid's first
  item and scroll with the stations, lifting the bar (`TrackScroll`). Coming back to the list reads it again once it is
  30 s old, but only while it stands at its top (`StationBrowser.show`), so a list scrolled down stays where it was; a
  refresh request, a sort and a country always reload. A failed load of an empty list shows the failure with Retry. A
  phone's bar has a search icon, which opens the
  app's search bar (`SearchInputRow`, the row alone: the shell's slot is already the elevated bar); a wide one has the search field, and the search page draws the same bar (`WideStationsBar`) with a
  live field in its place, so nothing moves. Its results are one list of the list's own cards in the list's grid
  (`StationCardGrid`, `stationCards`): stations by title or creator first, then those holding a matching song
  (`YmixStationSearch.all`). The page keeps its query, its results and their scroll while a station opened from it
  shows (`StationSearch`, a new `grid` with each result) and focuses its field only when it opens with no result; a
  failed search shows the failure with Retry, never another query's results. Opening a station plays nothing and never moves the played room
  (`YmixServices.room`, what `YmixLive` follows and the mini player shows): the screen shows the station from `room`
  when `room` is on it and has its state, else from `YmixServices.preview`, a second `YmixRoom` that never listens
  (`listen(false)`), keeps nothing in the settings and never drives the player (`StationSource`: `showsPlayedRoom`,
  `previewWanted`). It is laid out as the voting room was (`stationLayout`: the old window breakpoints, and the column
  layouts only with 600dp of screen beside the expanded rail): the phone's collapsing radio card over pinned Up next |
  Chat tabs, a short wide window's radio card beside the tabs, from 890dp (710dp wider than tall) the player column
  beside the tabs, from 1500dp beside Up next and Chat; the square radio art (`RadioArt`) with `YmixAmbience` while it
  plays here, no video (Now Playing shows it). While the player is not following this station a play button lies over
  the radio card or column (`JoinOverlay`, one button whose TV focus ring follows the card's shape; out of sync the
  "ymix sync" button is the focus stop and a tap anywhere on the card does the same); a tap moves `room` to the station and starts live mode (`room.join` + `YmixLive.start`), and the
  preview's state stays on screen until `room`'s own `state` for the station hands over, so nothing flashes; meanwhile
  the station playing before keeps playing. **A station is a playlist with a live head**: its
  whole playlist, in its own order, is both the Up next list (`UpNextList`) and, while followed, the player's queue
  (`YmixLive.arrange`), which loops. The song everyone hears is marked where it stands (`YmixLiveMark`; in Now Playing's
  queue through `LocalLiveHead`), and the song the player is on is drawn as any queue's current row; in sync they are one
  row. The ⋮ (`StationMenuItems`: Save as YouTube playlist, Download) reads the station's videos in the screen's own
  scope (`StationCopies`), so leaving the screen drops the read and nothing opens afterwards. A tap on another song plays it for this listener alone (out of sync, "ymix sync"), on the live one goes
  back in sync. The server's trim holds on the room's play only (`AppGraph.ymixPlayVideoId`); any other song gets the
  listener's own SponsorBlock, as outside ymix (`SponsorBlockCoordinator`). A song its creator takes out of the playlist stops as a queue's removed item does: the live one when
  the room's next play starts, seconds later (`YmixLive` loads it at its `now`, however much of the removed song its
  own copy had left), the one a listener plays out of sync at once, on to the song that followed it
  (`YmixLive.moveOnFrom`). **A station that stops being one**: following ends, and the player keeps what it plays
  as a queue of its own (no locks, not counted as a listener), when the station is deleted (`unknown_room`), when it
  goes off air (the song on plays to its end, then the queue goes on as any other; the screen shows the station off
  air once that song has ended, `YmixRoomState.playingAt`, no song marked live), when any other queue is played, and 20 s after `YmixLive.start` when no play of the station has loaded (the
  join never answered). The screen holds `room`
  (`YmixLive.holdOnScreen`) only while `room` is on its station, and the preview (`YmixServices.holdPreview`) while the
  preview is needed: left at once once `room` has the station, else 60 s after its last screen goes. It sets its Up
  next / Chat view on both rooms for its station only (`YmixRoom.view(…, roomId)`), so `room`'s join already carries
  it; chat, reports and blocks go to the room on screen; its `me` is the newer of that room's and `YmixRoom.me`. **In
  Discover and YT Music search** (one `SearchScreen`; not Library search) a station stands among the results, right
  after the video it is about to play: the next row of a list, the next cell of a grid (`FeedList`'s `inserts`, a
  `FeedInsert` by video id, keyed like the items). Every load of the results from the top (a query, a filter, a chip, a
  reload: `Pager.loads`) asks `YmixStations.searchSongs` as it starts, beside the YouTube search (`SearchStationSongs`
  in the `SearchSession`, `YmixStationSearch.kt`); the results never wait. An answer that came first is held and placed
  in the frame the results land in (a `Pager.State.Ready` names its `load` and keeps its `firstPage`), one that comes
  within a second after they landed (`LATE_STATIONS_MS`) is inserted then, a later one is dropped with its request, and
  an answer is its load's alone, so none reaches the results of a newer query. `placeStations` walks the first page's
  videos from the top: a video takes the first station in the service's order that starts it and has no place yet, at
  most one per video and two in all; later pages add none. The station is a row or a card of the feed's own: the
  picture of what the station plays now, stacked as a playlist's thumbnail is, with the ymix tag in its bottom-right corner, where a video has its length (`YmixThumbTag`), the matched video's
  title (two lines at most, so a card is no taller than a video's), then the people who ever listened as a station card counts them
  and "· station name", the name ellipsized and the count never cut. It says nothing of when the song plays, and opens
  through `onJoinStation`. **A station that comes after the results makes room in motion** (`InsertMotion`,
  `FeedInsertMotion.kt`): the late answer is held back one frame, in which the feed's entries take the modifiers that
  move them, lands in the next and the modifiers go again about 0.4 s later, so only a landing moves anything; a new
  page, a section opening, a load-more, a scroll and a resize lay out as in any feed, and stations the results came
  with are simply there. In a list the rows below slide down (the lazy list's `animateItem`, placement only) and the
  station's row fades in. A grid's rows are lazy items of several cards, and a card pushed on changes rows, which the
  lazy list does not follow, so each card and the items around the rows (`glidesToPlace`) is drawn from where the
  element of its key stood (`GlidePlaces`) to its new cell, and the station's card fades in. Only a feed given
  `inserts` (Search passes a map even when it is empty) does any of this; null takes none and changes nothing.
  A failed ask is logged and shows nothing.
- **ymix stations, creator side** (contract: ymix-server's `docs/station-protocol.md`) — pages over the station list
  (`YmixStationsUi.pages`): **My stations** (`YmixMyStations.kt`, signed in only) lists the account's stations from
  `YmixStations.mine` as ON AIR / OFF AIR / DRAFTS (an off-air one says why, `idle` included), and Create station.
  What the section holds of an account follows the signed-in one (`YmixStationsUi.accountId`, from
  `YmusicAccounts.state`): a change of it empties `mine` before the screens keyed on it read it again, signing out keeps
  the pages (a session that ends mid-edit loses no draft), and another account signing in closes the editors of the
  one before's saved stations. A page goes through `YmixStationsUi.close`, which stops what its editor was still
  reading (`StationEditor.close`). Edit on a station whose editor is open with unsaved edits brings that editor up
  (`openEditor`); without unsaved edits it is read fresh.
  A refused Go live says why like any creator call (`stationErrorText`: `too_few`). Every Create station
  (the list's, My stations') opens the sign-in page first while signed out, and the new station's editor once that page
  closes signed in (`YmixStationsSection`'s `createAfterSignIn`). The **editor**
  (`YmixStationEditor.kt` state, `YmixStationEditorScreen.kt`) creates and edits one: title (60 code points), optional
  country, the playlist (at most 200 videos; drag reorder, remove, Shuffle once), Go live from 15 playable videos (not unavailable, not
  `not_music`), Save draft; leaving with unsaved edits asks Discard, Cancel, or the bar's save, which closes the
  editor once saved (`DiscardDialog`: one line of buttons, the save under the other two where a narrow dialog can't fit
  them); an on-air
  station's edits go out as `edit` / `reorder` / `addVideos`. A save adds before it reorders (the reorder removes), but
  where the new videos don't fit beside the saved ones, as many of those the draft dropped as make the room are
  removed first: no more, since an on-air station refuses a removal that leaves it under 15 playable. A reorder
  refused `stale` reads the playlist again: with the same videos (a video's check moves `pver` too) the rows take their
  new flags and the reorder goes once more, the creator's order and removals kept; with other videos the draft becomes
  the service's playlist and the refusal is said. A creator button's label (`ButtonLabel`, the pills') steps
  down to 12sp before it ends in an ellipsis, and two buttons side by side (`ButtonPair`: Save draft with Go live, Add
  videos with Shuffle) share the row by what each label needs, the second going under the first where even their
  smallest labels don't fit. **The ticket**: creating and saving a station is free,
  and so is going live while no other station of the account is on air; going live while another is on air takes 1
  bought ticket, once per station (`YmixMyStation.liveCost`, and `YmixMyStations.liveCost` for a station not yet created;
  `MyStations.liveCost(stationId)` holds both, read again after a go-live, a stop and a delete, which change the other
  stations'). The editor's footer says it over Go live (`GoingLiveNote`: "Going live takes 1 ticket" or "Going live is
  free", neither while the cost isn't known; a new station's editor reads `mine` once when My stations doesn't hold
  it). Every Go live (the editor's, My stations' rows, the host's) goes through `YmixVoting.canAskGoLive(stationId)`,
  its button busy meanwhile: the cost is read again on every tap (`MyStations.freshLiveCost`), since the account's other
  stations going on and off air change it, and a failed read is said like any creator call. With the cost 1 and no
  bought ticket (`YmixRoom.me`) the ticket store opens (without Play's billing it is the buy-on-Android dialog, on a
  shell that offers no shop too) and nothing is saved; otherwise Go live? (`GoLiveDialog`) adds the ticket
  line with the account's bought tickets. A go-live refused `no_ticket` closes the dialog and opens the store the same
  way (`YmixVoting.goLiveRefused`). The live answer's `me` carries the balance after it, and the account's ticket
  history lists the ticket under the station's title (`YmixTicketEntry.Kind.STATION`, "Went live"). **Add videos** (`YmixStationAddVideos.kt`: a page on a
  phone, a dialog on tablets) takes Search (engine search), My playlists (the signed-in YouTube account's
  `/feed/playlists`) and Link (`resolveIncomingLink`: a video, its playlist, or a playlist); a row without a duration is
  read with `yt/videoMeta` before it is added; Add all on a playlist reads its pages first (all, or enough to fill the
  station's 200), the pill spinning and
  counting the rows read, and stops at the station's 200 saying so once. The **host view** (`YmixStationHost.kt`) is the station screen for its
  creator (`creator.userId` == the signed-in ymix account's id): Edit, Up next from `playlist()` with
  unavailable / not music / blocked flags and Jump (a tap plays just for them), Stop / Delete. Go live (`GoLiveDialog`, `YmixStationCreatorParts.kt`) asks
  first, with the ticket line when it takes one. **Saving a station as a playlist** and **downloading it** are for anyone, from the station's ⋮
  (`StationMenuItems` / `StationMenuEntries`, in the host's `HostMenu` too; `StationCopies` reads the station's videos
  first, the ⋮ spinning meanwhile). Save is the queue's Save as YouTube
  playlist (`YtPlaylistActions.saveAsPlaylist`) handed `stationVideoIds` (`YmixStationConvert.kt`: the ids from
  `YmixStations.videos`, in station order without the videos it skips). Download is the
  playlist download page: `stationDownloadPager` makes those videos a `Pager` holding one page and no continuation, for
  App's `openPlaylistDownload(title, pager)`, so the page lists them all and has no Load more.
  `queueStationDraft` makes the Now Playing queue a station's start (songs with a YouTube video, each once, no live
  stream; the first 200 and how many more were left out past the limit; a missing title or length read with
  `yt/videoMeta`), and `YmixStationsUi.openCreate(create: StationCreate)` opens a new station's editor that reads it
  (`StationEditor.startFrom`), the path a playlist made into a station takes too (`StationCreator`).

- **Remote play** (`RemotePlay.kt`) — `YmixServices.remotePlay`, also `AppGraph.remotePlay`: one
  `:remote-play` `RemoteDevices` per ymix service, when the shell's `YmixClients` carries a `RemoteDevicesApi`.
  A TV or desktop (`!platformUsesTouch`) publishes itself, listens on the local network and serves the graph's
  own player to its controllers, of one device at a time, while a ymusic account is signed in and `AppSettings.remoteControlAllowed` is on
  (default on); once either turns false the listener closes and the record is withdrawn. While the desktop itself
  plays on a TV (`RemotePlayMode.playingOn`) it turns every controller away, and closes the ones attached as it
  starts. Its switch and the
  "Controlled by …" line are on the ymusic account page (`RemoteControlPanel` through `LocalRemoteControl`). A
  controller's command that puts a song up opens Now Playing there (`AppGraph.showNowPlaying`, the TV's full-screen
  player; an open dialog is left alone). Protocol: [`remote-play/README.md`](../remote-play/README.md).
- **Play on TV** (`RemotePlayMode.kt`, `RemotePlayUi.kt`, `RoutedPlayer.kt`) — the controlling end
  (`RemotePlay.controls`): a phone or tablet plays on a TV or a computer, a computer on a TV only
  (`RemotePlay.playsOn`), and a TV on nothing. `AppGraph.player` is a `RoutedPlayer`: the device's own player
  (`AppGraph.localPlayer`) or, while `RemotePlayMode` is on, `RemoteDevices.player`; it is the one place playback is
  routed, so every screen, the transport and the media session (Android's, and the desktop's OS media surface, tray,
  dock and shortcuts) follow the other device without knowing. Whatever must act on this device's own audio (audio
  focus, effects, PiP, the surface, SponsorBlock, play history, the desktop's queue clear on quit) binds to
  `localPlayer`. `RemotePlayMode` owns the mode: the device list, only the devices this one plays on (read at start,
  when the side menu or the picker opens or the rail expands, every 10 s while the picker is open; never on a TV),
  `connect` (pauses the local player, stops its live station, offers the local queue or that station; a device
  switched to from another one played on, until the mode is left, is offered nothing and shows what it plays),
  `leave(stopPlayback)`, the 30 s it keeps showing a device that dropped before it gives up, a device another one
  controls (the account's install id tells controllers apart; the picker's row or the snackbar names the device in
  control, and it is not tried again) or that plays on a TV itself (the row or the snackbar names that TV), the volume keys
  (`stepVolume`: the Android shell's `dispatchKeyEvent` and, in a dialog's or a sheet's own window, `DialogVolumeKeys`;
  the desktop's Cmd/Ctrl+↑/↓; up raises the player's volume there to its maximum, then the device's system volume, and
  down lowers that one to `startDeviceVolume`, what it was on entering, then the player's), and `messages` for the
  snackbar. Nothing here shows a command's outcome before the device reports it. The entry is the side menu's or the
  rail's "Play on TV" item (`rememberPlayOnTvEntry`, shown once the account lists a device this one plays on), which
  opens `RemotePlayPicker`;
  `RemotePlayHost` holds the picker, the leave dialog, the volume pill and the snackbar. The leave dialog uses the
  shared `LeaveButtons` (`ElevatedBarDialog.kt`): Keep playing at the start, Cancel and Stop music at the end; Stop
  music is `leave(true)`, after which the device is stopped with an empty queue. Picking another device in the picker
  while one is played on (reconnecting included) asks the same about that one first, then
  `connect(next, stopPlayback)` leaves it as asked and dials the next, the picker staying open; a device still being
  connected to is given up without asking. While another device plays, Now
  Playing's quality menu lists that device's qualities and picks for it (shown only when the device reports any);
  speed stays, and so do pitch, the equalizer (its preset menu, faders and knobs, and Settings' Equalizer row) and the
  sleep timer where the device lists `sound` (`PlayingOn.takesSound`): they set the device's own, it runs the timer,
  and its "Use system sound effects" shows, read-only, while on there. What cannot reach the other device is hidden
  (`LocalPlayingOn`): captions, SponsorBlock, reload, and the sound controls of a device without `sound`. Local files do not play on another device: they are refused with a
  message. A station does (`LiveMode.kt`): the screens steer a `LiveMode`, and `YmixServices.live` is a `RoutedLive`,
  this device's own `YmixLive` (`YmixServices.localLive`, what its own player's locks, SponsorBlock and the hosting
  end bind to) or, while a device with the `live` capability plays, a `RemoteLiveMode` built on what that device
  reports (`RemotePlayer.live`). Join, pick and "ymix sync" go to the device as `liveJoin` / `livePick` /
  `liveSync`; pause, seek, skip and a tap in the queue are the ordinary commands, which take the device out of sync
  exactly as they do on it; playing another queue or Stop music leaves the station. This device's `room` only
  watches the device's station (never listens, so the device is the one listener), which is where the station
  screen, Now Playing's station line and the live mark come from. The hosting end is `StationLiveHost`, handed to
  `RemoteHost`: it reports a followed station, never a voting room. On `connect`, a device already following a
  station is shown as it is; a station this device followed is handed over (`liveJoin` with `ifIdle`) unless the
  device is playing. A device without `live` keeps the "stations can't play on another device" message.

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

- **Import from YMusic V3** (`LegacyImport.kt`, `LegacyImportUi.kt`; `AppGraph.legacyImportSource`, Android only, off in a
  guest launch) — offered once at app start (`LegacyImportController.promptOnce`, until imported or dismissed; it waits
  behind the update and Claim Premium prompts) and from Settings › Content while YMusic V3 is installed. The user picks
  among the categories that have rows. Importing again adds what is missing and doubles nothing:
  - Top tracks (watch history, YouTube and local): the watch time of the two apps added up, and the later play
    (`PlayHistoryStore.merge`). `imported_watch_time` in `play-history.db` records what each song already brought, so
    another import adds only what YMusic V3 has counted since, and a song deleted here stays deleted. Imported songs are
    exempt from the 200-row limit. A video's saved card is only filled in, never replaced.
  - Playlists merge by name. A song is its Library item's `playlistCode`, else the code the file will get once it is
    scanned (video id, or size and duration), so it shows up when its folder joins the Library.
  - Play again queues keep their id and time (`PlayAgainStore.import`); one played here since is left alone. A local song
    that is neither in the Library nor from YouTube is dropped.
  - Searches go after the ones made here; SponsorBlock exceptions are added; a setting is copied only while unset here.

  Then it lists the folders YMusic V3 used that the Library lacks. "Add folder" is the usual pick and scan, followed by
  another import of the categories with local files.

- **Custom feeds** (Home only: `FeedSession(customFeeds = …)`, a `CustomFeedSource` over `createCustomFeed` /
  `deleteCustomFeed`) — the "+ Custom feed" chip (`YtChip.createsFeed`, a "+" before its title) selects like any chip;
  its page carries `customFeedForm`, which `FeedList` shows in place of the feed (`CustomFeedFormPane`: YouTube's
  title and placeholder, a prompt of at most 600 characters kept in `Pager.State.Ready.customFeedPrompt`, the
  example prompts appending to it, Create, the disclaimer). `Pager.createCustomFeed` waits on YouTube's pending line,
  then inserts `insertedChip` at `insertedChipIndex`, selected, with its feed; a failure shows under the field
  (`customFeedFailure`: YouTube's refusal with its code, else the error message). The selected chip with a
  `deleteToken` has ⋮ → Delete → "Delete feed?"; `Pager.deleteCustomFeed` drops the chip, selects the token-less
  "All", reloads and says "<name> feed deleted" (`customFeedDeleted`); a failure goes to the snackbar.

- **Watch history** (`WatchHistory.kt`) — a video carrying `historyRemoveToken` (the `/feed/history` page, the Library
  tab's History section) has ⋮ → Remove from watch history. YouTube forgets every view of that video, so
  `AppGraph.removeFromWatchHistory` drops all its history rows from every open feed; a failure keeps them. Either way the
  snackbar says so. `App` provides the action (`LocalRemoveFromWatchHistory`).

- **Removing a feed item** (`Pager.removeItems`: from the watch history, from a playlist) — a section left empty goes
  too, and focus on the removed row moves to the next item left, else to Show more, else to the last item
  (`RemovedItemFocus.kt`).

- **Loading more** — every Show more / Load more / more replies and its Retry goes through `LoadMoreFocus`
  (`LoadMoreFocus.kt`): activating it focuses the spinner (`LoadingMoreIndicator`, read as "Loading"), and when the
  page settles focus moves to the first new item, else to the control that is back, else to the last item. A collapsed
  section's Show more (N) focuses the first revealed item; Show less keeps focus on the (keyed) toggle.

- **Thumbnails** — render through `:image-loader` (`LocalImageLoader` provided from `AppGraph.imageLoader`; null
  keeps placeholder boxes).

- **Localization** — every user-facing string lives in `commonMain/composeResources/values*/strings.xml` (en base +
  ~50 locales — add every new key to ALL `values-*` files; plurals + `%1$s` args; brand marks untranslated by
  omission — missing keys fall back to base) — never hardcode UI text (dev-only CatalogueScreen exempt).
  - `:commonUi:generateStringTables` (`buildSrc/.../StringTables.kt`) turns those files into one UTF-8 table per locale,
    packed as `files/strings/<locale>`, and the `Res.string.*` / `Res.plurals.*` / `Res.array.*` accessors, each a
    position in the tables. Compose resources handles only the drawables.
  - Read them with `io.ymusic.ui.strings.stringResource` / `getString` and siblings — `org.jetbrains.compose.resources`
    has functions of the same names, which don't take these accessors.
  - A new language needs its `values-*` folder, a `UiLanguages` entry and its rule in `strings/PluralCategory.kt`.
  - The `AppSettings.uiLanguage` setting drives `applyUiLocale` (expect/actual; JVM/Android set the default locale,
    iOS = next launch).
  - `App` rebuilds under `key(tag)` with `LocalLayoutDirection` derived from the effective locale (RTL mirrors the
    whole UI).
  - `SettingsScreen` hosts the picker.
  - Visual check: `:desktopApp:jvmTest` LocaleSnapshotTest renders en/vi/ar PNGs.
