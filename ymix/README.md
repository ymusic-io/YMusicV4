# :ymix

Module detail for the one-line summary in the root [`AGENTS.md`](../AGENTS.md).

The client of ymix: shared live music-video channels. A **station** is a playlist one account made, played in a fixed
looping order to everyone who joins, in sync, while it is on air; a **room** (`global` and one per country) plays what
votes decide. Everyone in one hears the same track at the same position. Creating a station, liking one and voting need
a ymusic account (`:ymusic-account`); listening needs nothing. Stations replace rooms in the app; rooms keep working
for shipped apps. Wire contracts of record: `docs/ymix/station-protocol.md` and the `room-protocol.md` it extends
(private docs); server side in `ymusic-server-public` (`src/routes/ymix.ts`, `src/ymix/`).

- **`YmixApi` / `HttpYmixApi`** — every REST call over `KmpHttpClient`, against the ymix service at
  remote config's `features.ymixUrl` (`time(origin)` against a leaf's origin too), plus `live(origin, authorization)`: the live
  channel on a leaf as a `kmpHttp` web socket flow (`webSocketEvents`). Failure is thrown like `HttpYmusicAccountApi`:
  `CaptchaRequired(ticket)` for a 428, `YmixRefusal(reason)` for a refusal (code
  `ymix:<reason>` for the protocol's reasons, E94003 otherwise; extra fields ride along: a cooldown's `until`, a
  station's `live` `videoIds`, `too_few` `min`, `too_many` `max`), a
  kmpHttp transport failure, `YmixGatewayFailure(status)` for a 502–504 without a JSON reason (a gateway answering
  while the service is away: the `network` category, so no crash record), and E94001/2/4/5 for answers off the contract
  (E94015 for a station answer).
- **`YmixRoom`** — the played room of a ymix service (commonUi's `YmixServices.room`), and a second one that only shows
  a station on screen the played one isn't on (`YmixServices.preview`: no settings, never listening): `join(roomId)` (a room or a station id) /
  `leave()`, and `state` (`YmixRoomState`: connection, now / next plays, the chart, watched songs, chat, listeners, `me`,
  `myVotes`, the room's rules; a station's `station` and `playlist`). One socket per
  instance; switching rooms or stations is another `join` on it. It reconnects when the socket fails or closes, after a
  random wait (half to all of a backoff doubling 1 → 30 s; 0.5–5 s after a socket that stayed open 30 s, the only
  thing that starts the backoff over), after `bye`'s `retryMs`, when nothing arrives for 45 s (the server's `listeners`
  every 15 s keeps a healthy socket talking; OkHttp does not surface protocol pings), and whenever the
  account signs in or out (the token rides the upgrade). A message off the contract is skipped and
  logged (E94006). Room frames before the joined room's `state` are dropped.
- **Ranking (protocol 3)** — the UI says what is on screen: `view(chart, chat)` (sent as `view`, and inside every
  `join`; one given a `roomId` counts only while that room is joined, so it can be set before the `join` that carries
  it), so the room streams the chart only to a screen showing the room and the chat only to one showing the chat;
  `watch(ids)` (≤ 30, `watched` answers) follows songs outside the chart, e.g. search results. The chart is a
  `SortedIndexMap` (items + keys + key → index; `put` moves an entry a step at a time, no sort) in
  `YmixChartOrder` (`score DESC, at DESC, videoId ASC`), holding n + 1; each applied `chart` / `rank` frame publishes the
  first n as one list, `state.top`, where the rank is the position. Every entry, watched song and `Me` is kept only when
  its `ver` is higher than the held one; `score` 0 drops a song. A `rank` / `chat` / `chatHide` whose `p` is not the
  stream's last `ev` (or, after a snapshot, one it covers) means a missed frame: that stream waits and `view` is sent
  again for a fresh `chart` / `chatTail`. `now` / `next` order by `seq`. A reconnect to the room the held state is for
  joins with `since` = the last `ev` seen (only when every viewed stream is linked) and stays LIVE on the held state.
  While a stream is not viewed its part of `state` stays as last received; a `state` replaces the chart and chat (empty
  when not viewed) and keeps the held listener count when it has none.
- **Stations** — `YmixStations` (`YmixServices.stations`) makes the REST calls: browsing (`list(sort, country, offset)`
  30 a page in `YmixStationSort` order: recommended (the default: featured, then most listening, then newest; a later
  page may repeat a station, which the list drops), listening, popular, liked, newest; `countries()` with the
  caller's own, `opensOn`; `search(query)`, the stations found by title or creator and those
  holding a matching song (`withSong`); `searchSongs(query)`, the stations whose playlist holds a song whose title
  matches, each with those songs' `videoIds` (the soonest to start first), at most 10, the most liked first; `get(id)` with the account's `liked`; `videos(id)`, any station's title and playlist without the videos it skips, to
  save it as a playlist) sends the session when there is one, and a dead one ends and the
  call goes again signed out. `like` / `unlike` and the creator's calls need it: `mine()` (`YmixMyStations`: each
  `YmixMyStation`'s `videoCount` and `offReason`, `idle` after 30 days with no listener, and `liveCost`, the bought tickets going live would take now: 1 while another of the account's stations is on air, for a station that hasn't paid before, else 0, so it changes as the others go on and off air (a stop, a delete, the idle off); the list's own `liveCost` is that of a station not yet created), `create(title, country, videos)` with 1–200 `YmixVideoClaim`s (a station holds at most 200: adding past it is refused `too_many` with its `max`) (the app's own reading of each
  video, unverified; always free), `edit`, `playlist` (`pver`, `YmixStationVideo` rows with `state` (`unavailable` and `not_music` skipped) and `blockedIn`),
  `addVideos` and `reorder(pver, videoIds)` (each answers the new `pver`; reorder is refused `stale`: read it again), `jump` (`video_unavailable` for a skipped video), `goLive` (any number of an account's stations at once; it takes the station's `liveCost` in the same write and is refused `no_ticket` without the ticket; its `me` goes to
  `YmixRoom.me`), `stop`, `delete`. Listening is `YmixRoom.join(stationId)` (`YmixStation.isStationId`: `s` + a number):
  the `join` carries `install` (`YmusicAccounts.installId()`), so a signed-out listener counts as one person, and only
  while `listen(true)` (true until set): every `join`'s view and every `view` carries it as `listen` (the
  service reads it absent as true), and a change on a joined socket is sent as a `view`, so a socket can watch without
  being counted; commonUi's `YmixLive` has the played room listen exactly while it follows it. A station's view is
  `view(chat, playlist)` (no chart, votes or `watch`). `state.station` comes from the `state` and each
  `station` frame, kept only when its `ver` is higher; its `now` / `listeners` are as of that ver, `state.now` /
  `listeners` are live. No frame says a play ended: `state.now` stays until the next `now`, and
  `state.playingAt(serverNow)` is the play on at that time, null once the last play of a station gone off air has
  ended (going off air also withdraws a locked-in `next`, with no frame of its own). A deleted station answers
  `error` `unknown_room` (`state.error`). `state.playlist` (`pver`, `items`: the whole playlist in its own
  order, without the videos it skips) comes from the `state` and `playlist` frames, to a socket that views it or
  listens: a listener's player holds it as its queue. A play starting never changes it. A `playlist` without the video
  of the held `next` drops that `next`: its creator removed the video, which withdraws the play, and no frame of its
  own says so. A reconnect resumes with
  `since` and the held `pver`: the service sends a `playlist` after the replayed frames only when it changed. Listening and drafts take no
  ticket; going live may take one (`liveCost`).
- **Live topology** — the socket goes to a leaf (a regional server). Before every connect `GET /v1/ymix/time` goes
  to every one of `YmixRoom`'s `leaves` at once (`AppGraph` follows remote config's `features.ymixLeaves`; a
  `-PuseLocalServerIp` build's own ymix server is its only leaf): the first to answer 200 takes the socket, `<origin>/v1/ymix/live`, its answer is
  a clock sample, and the rest are cancelled. None answering is a failed connect, backed off like any. Signed in, the upgrade carries
  `Authorization: Ticket <ticket>` from `POST /v1/ymix/live-ticket`, fetched again within a minute of its
  `expiresAt`; a 401 on a signed-in upgrade only drops the ticket (retry at once), a 401 from the ticket call
  itself ends the session. A 404 or a 502–504 (whatever the body: a gateway, `unavailable`) from the ticket call is a
  failed connect, backed off like any (a 502–504 to the upgrade too) and asked again on the next; the session token
  never goes on the socket (a leaf refuses it).
- **Clock** — `serverNow()`: every `pong` is a sample, the keepalive's (a `ping` after 25 s without sending) and
  a batch of five `ping`s on every connect and after a clock gap (the monotonic clock more than 1 s behind the wall
  clock since the last batch: the device slept; checked on the 5 s watchdog tick, and it drops the held samples); the
  offset is the best kept sample's (the best 8 of the last 15 minutes by half-rtt plus drift); `state.serverNow`
  seeds it until the first pong; the leaf race's answer is a sample, and the API host's `GET /v1/ymix/time` samples
  stand in when the socket can't connect.
- **Votes, chat, reports** — `vote` / `chat` / `deleteMessage` / `reportMessage` / `block` use
  `YmusicAccounts.sessionToken()`; an `unauthorized` answer calls `YmusicAccounts.sessionEnded()`. Every
  vote counts 1 per ticket and an account may put any number of its tickets on one song in a round:
  `vote(videoId, amount)` (`amount` ≥ 1, sent only when not 1; `no_ticket` when the account holds fewer).
  A vote's answer is `{me}` only and updates `me`; the song's numbers come from the live channel, and so do the
  account's own tickets per song this round, `YmixRoomState.myVotes` (`YmixMyVotes`, newest vote first, at most 100;
  a song not in it holds none): `me.votes.init {room, v: [[videoId, tickets], …]}` on joining replaces them,
  `me.votes.append {room, v}` sets each song's new total (not a delta) and moves it to the front, and
  `me.votes.drop {room, v: [videoId, …]}` takes songs out. A song's round ending takes it out too: `now` (it plays),
  `next` (locked in) and a `chart` / `rank` entry with score 0 (played, removed, blocklisted). These frames apply when
  their `room` is the joined one, before its `state` too; a room switch and an account change empty the list. The
  UI's run of votes bridges the account's count between the vote's answer and its append. Blocks belong to the account
  and the service applies them: it leaves the account's blocked authors out of `state.chat`, `chatTail` and live `chat`
  frames. `block` also drops the author's held messages and hides them for the rest of that sign-in (frames in flight).
  There is no UI to undo a block yet (`YmixApi.unblock` is the call for it).
  `reportUnplayable(seq)` is best effort.
- **Vote claims** — `vote(videoId, meta)` sends `YmixVideoMeta` (the app's own reading of the video: engine
  `yt/videoMeta`) as the contract's unverified `meta` claim; `ageGated` and `notFound` are checked locally, never sent. The app reads
  it only when the service lacks the song: its `watched` entry says `known` false, or a vote without it is refused
  `meta_required` (then voted again once with it).
  `YmixFilter` is the service's filter run on it first (no such video on YouTube, live, `Music` category, family-safe / age gate, the room's
  length range, region: every country in the room's `regions`) and answers the service's reasons, so a refusal is
  worded like the service's.
- **Premium and donor badges** — `Me.premium`: the account made a purchase (tickets or a coffee); only Premium accounts
  chat, and a chat refusal for the rest is `not_premium`. `Me.badge` (`YmixBadge`: gold, platinum, diamond, crown;
  null for none or a name this build doesn't know) is the account's donor badge; chat messages carry their author's
  `badge`. What each badge takes is the service's own: no client holds or shows it, nor the account's
  spending. `canChat` is the service's verdict (Premium, not muted).
- **Nicknames** — a chat message names its author by `nickname` (with `userId` for blocking); another account's
  username never leaves the service. `Me.nickname` is the account's own (the thank-you, the composer), and a `me`
  frame carries a nickname changed on another device.
- **The account outside a room** — `YmixRoom.me`: `GET /v1/ymix/me` once the service has ymix on and an account is
  signed in (the played room only: an instance without settings, the preview, makes no such call), then every room
  `state` / `me` frame, vote answer and purchase (`applyAccount`), each kept only when its
  `ver` is higher; null while signed out. `AppGraph.premium` reads its `premium`.
- **Rules** — `state.rules` (`YmixRules`: min / max duration, lock-in, regions, the free ticket's refill), from the
  `rules` object of the room's `state`; until one arrives (or from a server without it) the defaults for the room:
  2–10 min, lock-in 20 s, Global needing ID, IN, BR, MX and US, a country room its own country.
  They drive `YmixFilter`, the search-result length rule (`YmixRules.fits`) and the screen's lock-in countdowns.
- **Store (billing)** — `YmixApi.products()` (`GET /v1/billing/products`: id = the Google Play product id, `kind`
  `consumable` or `subscription`, `group` `tickets` (bundles `tickets_20/50/100`) or `coffee` (one-time `coffee_N`,
  monthly `coffee_monthly_N`, N = coffees), the `tickets` one purchase or renewal grants and its `valueCents`; an
  unknown kind or group is left out) and
  `verifyGooglePurchase(token, purchaseToken, productId, reattach, replaces)` (`POST /v1/billing/google`; `replaces`
  is the monthly coffee's token a plan change switches from, which the service cancels at Play, ignoring one it can't).
  Its known refusals are `invalid_purchase`, `purchase_other_account` (409: another account's purchase; `reattach`
  moves an active subscription) and `billing_unavailable`; its answer is the account (`me`), `granted` (the tickets
  added), `premiumAwarded` (this purchase made the account Premium) and `badgeAwarded` (the badge it newly reached,
  else null); an answer off the contract is E94008.
  `YmixStore` (`YmixServices.store`) makes the verify call with the session token and applies the
  answered `Me` to the room when its `ver` is newer (`YmixRoom.applyAccount`: nickname, tickets, Premium, badge, canChat; the
  room's canVote stays). `YmixStore.obfuscatedAccountId(id)` is the hash every Play purchase carries. Buying itself
  (Play Billing) lives in the Android shell behind commonUi's `StoreBilling`.

The app gets its ymix service from remote config, `features.ymixUrl` (an `https://` origin; the cached config at start,
then each one fetched); without one there is no ymix at all, and a changed url rebuilds every ymix client on the new one.
`-PuseLocalServerIp` (Rust debug: `YMUSIC_DEV_YMIX_URL`) points it at a dev server instead. The service switches ymix off remotely: `GET /v1/ymix/rooms` answers
`"enabled": false`; its last answer is kept (`ymix.enabled`), asked at every start, and so is its `stations` (true on a
service with stations, missing reads as false; `ymix.stations`). `YmixRoom.enabled` is both answers and a non-empty
leaf list: without stations or a leaf ymix stays hidden.

UI: `commonUi` `YmixScreen` (drawer section ymix while `YmixRoom.enabled`) and the
player's live mode, `YmixLive`, which follows `state.now` at `serverNow() - startsAt`.
