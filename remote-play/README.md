# :remote-play

Module detail for the one-line summary in the root [`AGENTS.md`](../AGENTS.md). This file is the protocol's
specification of record: another client (the Rust desktop app) is written from it.

Remote play lets one device of a ymusic account control playback on another device signed in to the same account:
a phone picks "play on my TV" and from then on its play actions happen on the TV.

- The **host** (a TV or desktop) owns playback. Its `Player` and queue are the truth.
- The **controller** (a phone, or a computer playing on a TV) shows the host's state and sends commands. It plays
  nothing itself.
- Nothing about a session is stored on the server.

Traffic is encrypted and authenticated with the host's record key mixed with a fresh key exchange, on the local
network and on the relay alike; relay traffic additionally rides TLS to the server. The service stores that key in
the host's record and serves it to the account's devices, so the service is trusted with it: it could control the
host itself or sit in the middle of a session it relays, though a session it only recorded stays closed to it. Anyone
else, without the key, reads and forges nothing.

No UI lives here. The module has no Compose dependency.

## Kotlin surface

| Type | What it is |
|---|---|
| `RemoteDevices` | Both ends against one account service. Host: `publish(host, identity)` (record, LAN listener, relay pairs) until cancelled, `unpublish()` when it stops being a device. Controller: `list()`, `connect(device, stopPlayback)`, `leave(stopPlayback)`, `connection: StateFlow<RemoteConnection>`, `player: RemotePlayer`. |
| `RemoteHost` | Binds a `Player` to its controllers, of one device at a time ([One controller at a time](#one-controller-at-a-time)): `serve(pipe, key, transport, log)` per connection, `controllers: StateFlow<List<RemoteController>>`. `playingOn: StateFlow<String?>` names the device the host itself plays on, and while it does nobody controls the host. `onPlayTaken` runs on the player's thread each time a controller's command put a song up (see [Commands](#commands)). Given a `RemoteLiveHost` it reports and steers the host's [live station](#live-station). |
| `RemotePlayer` | The host as a `Player`: state from the wire, mutators become commands. `device`, `refusals`, `capabilities`, `offer(queue, positionMs)`, and for a live station `live`, `liveJoin`, `liveSync`, `livePick`. With `sound` its `config` carries the host's pitch and [tone](#sound) and `sleepTimerMs`/`sleepAfterCurrent` its sleeps, all set through the `Player` setters. |
| `RemoteLiveHost`, `RemoteLiveState` | A host's own live mode as `RemoteHost` drives it, and the station it follows as it reports it. The module knows nothing of ymix: the app adapts its live mode to the interface. |
| `RemoteConnection` | `Off`, `ConnectingLan`, `WaitingForDevice`, `ConnectedLan`, `ConnectedRelay`, `Lost(reason, code, retryInMs, controller, playingOn)`. |
| `RemoteDevice` | A listed device: `online`, `proto`, `protoMin`, and `versionGap` (which of the two has to update, known before connecting). |
| `RemoteCapability`, `RemoteVersionGap` | Wire names of the capabilities; which end is too old when two builds share no version. See [Compatibility](#compatibility). |
| `RemoteDevicesApi` / `HttpRemoteDevicesApi` | The service calls below over `KmpHttpClient`. |
| `BytePipe` | What both transports are to the protocol: whole frames in, whole frames out, `close()`. |
| `RemoteDeviceIdentity`, `remoteDeviceName`, `defaultRemoteDeviceName` | A device's published name and kind; the name sanitised to what the service accepts. |
| `RemoteCommand`, `RemoteRefusalReason`, `RemoteRefusal` | Wire names of commands and refusal reasons; a refused command as the UI hears it. |

`commonUi`'s `RemotePlay` (on `AppGraph.remotePlay`) owns one `RemoteDevices` per account service. On a TV or desktop
it publishes while a ymusic account is signed in and `AppSettings.remoteControlAllowed` is on (default on), and
withdraws (`unpublish()`) when either turns false. On a phone or a computer, `RemotePlayMode` (on
`AppGraph.remotePlayMode`) is "Play on TV": it lists the devices (a computer only the TVs), connects, and hands
`RemoteDevices.player` to the app's routed player. A computer is both ends at once.

## Service

Base url: the ymix service's. Every call carries `Authorization: Bearer <ymusic session token>`.

| Call | Body → answer |
|---|---|
| `PUT /v1/account/device` | `{"name","kind","proto","protoMin"?,"key","lan"}` → `{"want":[{"pair","from","name","platform"}],"pollMs":30000}` |
| `DELETE /v1/account/device` | → 204 |
| `GET /v1/account/devices` | → `{"devices":[{"id","name","kind","online","seenAt","proto","protoMin"?,"key","lan"}],"pollMs":30000}` |
| `POST /v1/account/devices/:id/connect` | → `{"pair","relay":"/v1/account/relay"}`; 404 `not_found` when the device is not online. Idempotent: asking again answers the same live pair. |
| `DELETE /v1/account/devices/:id/connect` | → 204. Takes the caller's request back. Idempotent. |
| `GET /v1/account/relay?pair=<id>` | WebSocket, see [Relay](#relay). |

Record fields:

- `name`: 1 to 40 code points, one line, no control characters, trimmed. `remoteDeviceName` produces it. The service
  trims with JavaScript's `trim`, which also takes U+FEFF: treat it as white space.
- `kind`: `tv` or `desktop`. A controller lists a device of a kind it does not know like any other, under a plain
  device icon and without a kind line.
- `proto`: the newest wire version the device speaks, the same number as the `v` of its hello. This spec is version 1.
- `protoMin`: the oldest wire version it still speaks, the `min` of its hello. A record without it speaks every
  version from 1 to `proto`, so a build sends it only once it has dropped version 1. See
  [Compatibility](#compatibility).
- `key`: 32 random bytes as 43 characters of unpadded base64url. A device makes a new key each time it starts
  publishing (the app's start, a sign-in, control allowed again) and keeps it in memory only.
- `lan`: `null`, or `{"addrs":[1 to 4 IPv4 literals],"port":n}`. An IPv4 literal is a dotted quad of octets 0 to
  255 without leading zeros; no other address is published, connected to or stored (the service refuses a record
  holding one with `invalid_lan`). A device with no usable IPv4 address sends `null` and is reached through the relay.
  A controller drops a listed entry that is not an IPv4 literal, and reads a `lan` with none left as `null`.

The list holds every other session of the account that is a known device, online or not, online ones first and then
by name, at most 32 of them. `online` is true while the device's record is live (it sent a `PUT` within the service's
window); `seenAt` (ms, or null) is when it last published. An offline device cannot be connected to, whatever else
its entry carries: the service still sends `proto`, `key` and `lan` for a device 40 to 90 s after its last `PUT` and
null after that, and a controller drops them either way. A device stays in the list, offline, after its app closes:
only `DELETE /v1/account/device` takes it out. A list entry without `online` counts as online when it carries a key
and a `proto`. An entry without an `id` is skipped, and fields a controller does not know are ignored.

Refusals are `{"error":"<reason>"}`: 400 `invalid_name|invalid_kind|invalid_proto|invalid_key|invalid_lan`, 401
`unauthorized`, 404 `not_found`, 429 `too_many` (16 live records per account, 4 live pairs per asking session, 8 per
device). A record lives 90 s after its last `PUT`. Read the reason, not the status: a process that does not serve
these routes answers 404 with `"error":"Not Found"`, which is not `not_found` and does not mean the device is off.
A `DELETE` or `POST` without a body must not carry `content-type: application/json` (the service answers that 400).

What the client does with it:

- **Host.** One `PUT` every `pollMs` (clamped to 5 s to 10 min) is its only periodic work while nobody controls it.
  `want` lists the pairs phones asked for that this device is not on: it opens one relay socket per listed pair it has
  no socket for, at most 8 at once, and never two for one pair. It sends `DELETE /v1/account/device` only when it
  stops being a device: the setting turned off, or signed out. An app that closes or goes to the background closes its
  listener and sends nothing, so the device stays listed, offline. A 401 ends the session locally and stops
  publishing. A relay socket closed with 1001 means the service restarted and holds nothing: the
  host sends its `PUT` again 5 s later and every 5 s for the next minute, so its controllers find it and their new
  pairs are seen quickly.
- **Controller.** `list()` is one `GET`, made when the user is about to look at it: once signed in at app start, when
  the side menu opens, when the device picker opens and every 10 s while the picker is open. Nothing polls in the
  background. Only an online device can be connected to. `connect` asks for a pair while it tries the local addresses. When a
  local address wins, and when the user leaves the mode, it sends `DELETE …/connect` so the host stops waiting on the
  relay.

## Transports

Both carry the same frames. A frame is at most 262,144 bytes (256 KiB).

### Local network

The host listens on a TCP port the OS picks, on every IPv4 interface (never IPv6), and publishes it with up to 4 of its addresses
(private IPv4 first, then other IPv4; no loopback, no link-local, never IPv6). A frame on the wire is a 4-byte
big-endian length followed by that many bytes. A length of 0 or above 262,144 ends the connection.

The controller connects to every published address at once. An address has 1.5 s to connect and finish the handshake
(both hellos and the controller's `hi`); the host's first `state` then has a bound of its own ([Session](#session)).
Only IPv4 literals are connected to; a name is never looked up. A side that reads nothing for 35 s (past a controller's
10 s pings and their answers) ends the connection.

The host holds at most 4 connections that have not yet proved the key; a fifth is closed at once. A connection that
fails before it is set up (its peer reset it before the host accepted it) is closed and the host goes on listening;
only a failure of the listener itself stops it.

### Relay

One WebSocket per side per pair. The upgrade always succeeds; a refusal arrives as a close code.

- Binary messages are forwarded to the other side verbatim. One binary message is one frame. Send only binary.
- Text frames come from the server: `{"t":"peer","on":true|false}` says whether the other side is on the pair. The
  first frame after joining is always one of these. Other text frames are ignored.
- Close codes: 4401 session ended, 4404 unknown, expired or withdrawn pair, 4408 the pair went 60 s without both sides,
  4409 a newer socket of the same session took the pair, 4429 rate limit, 1009 frame too big, 1001 server restart.
- Rate limit per side of a pair, carried across rejoins: 200 frames and 1 MiB per 10 s, in windows the server starts
  at a side's first frame after the last window ended. Past it the side's socket is closed with 4429.
- The server pings; a client sends no keep-alive of its own.

**The budget.** A side never reaches that limit: every frame it sends on the relay first takes from two buckets kept
per pair, through every socket the side opens for it. Frames: 60 at once, refilled at 12 per second. Bytes: 393,216
at once, refilled at 57,344 per second. A frame waits, in order, until both have room. No 10 s then holds more than
180 frames or 944 KiB. A waiting sender is why messages are batched ([Messages](#messages)).

A **stay** is one period of the peer being on the pair. Each stay carries one handshake and one session, exactly as
one TCP connection does:

- A stay begins at `peer on`. It also begins when a hello frame arrives while no stay is open, or the open stay
  already had its hello: the peer started over.
- A stay ends at `peer off`, at the next stay's beginning, and when the socket ends.
- Each side sends its hello when a stay begins.

Either side may come back to the same pair within 60 s of losing its socket. After 4404, 4408 or 1001 the pair is
gone and the controller asks `connect` again. After 4429 the controller stays away 10 to 20 s and the host comes back
at its next poll. After 4409 another socket of the same session has the pair: a controller joins again (which takes
it back), a host's socket is simply finished.

The host on a pair:

- A stay that ends before its handshake finished (the controller's socket was replaced, or it came with an old key
  and comes again with the new one) does not make the host leave: it waits for the next stay. After 3 such stays in
  a row it leaves the pair.
- When the host ends a session itself while the controller is still on the pair (a frame that did not open, a
  controller too far behind, one it told `taken`), it closes its socket and joins the pair again: the controller is told `peer off` and
  starts over at once. Nothing else would tell it.

## Frames

The first byte of a frame is its type.

| Type | Meaning |
|---|---|
| 1 | Hello, in the clear |
| 2 | Sealed, last (or only) frame of a message |
| 3 | Sealed, more frames of the same message follow |

Any other type ends the connection.

### Hello

`0x01` followed by UTF-8 JSON:

```json
{"v":1,"min":1,"role":"controller","nonce":"<16 bytes>","pub":"<65 bytes>"}
```

- `v`: the newest wire version the sender speaks.
- `min`: the oldest wire version it still speaks, 1 to `v`. A hello without it speaks `v` only. The session runs at
  the lower of the two `v`; when that is below either `min` the two share no version and both ends close
  ([Compatibility](#compatibility)).
- `role`: `controller` or `host`. A peer of the same role ends the connection.
- `nonce`: 16 random bytes, base64url without padding.
- `pub`: a P-256 public key made for this connection only and never stored, as the uncompressed point
  (`0x04 ‖ X ‖ Y`, 65 bytes), base64url without padding.

The hello holds nothing else: no account, no device name, no queue fact. A receiver ignores fields it does not know
and accepts base64 with or without padding.

Both sides send their hello as soon as the connection (or stay) begins, without waiting for the other. A receiver
checks that `pub` is a point on the curve and not the point at infinity; a bad point ends the connection.

On a relay, sealed frames of an earlier stay may still arrive before the peer's hello: up to 64 sealed frames are
skipped while waiting for it.

### Keys

```
shared  = ECDH(own private key, peer public key)          the X coordinate, 32 bytes
master  = HMAC-SHA256(key = record key,
                      "ymusic remote-play v1" ‖ shared ‖ nonce_c ‖ nonce_h ‖ pub_c ‖ pub_h
                      ‖ SHA-256(hello_c) ‖ SHA-256(hello_h))
c2h_enc = HMAC-SHA256(key = master, "c2h enc")            controller → host
c2h_mac = HMAC-SHA256(key = master, "c2h mac")
h2c_enc = HMAC-SHA256(key = master, "h2c enc")            host → controller
h2c_mac = HMAC-SHA256(key = master, "h2c mac")
```

`_c` is the controller's hello value, `_h` the host's; nonces and public keys go in as raw bytes, labels as ASCII.
`hello_c` and `hello_h` are the two hello frames byte for byte as they crossed the pipe, the leading `0x01`
included, each hashed as it was sent and as it was received. Everything a hello says (`v`, `min` and `role` among
it) is thus bound into the keys: a hello changed on the way leaves the two ends with different keys, and the first
sealed frame does not open. Only a version gap is read before there is a key: a hello changed to fake one ends the
connection, as dropping it would.

### Sealed frames

Each direction counts its sealed frames from 0. The counter is 64 bits, goes up by one per frame and is never sent.

```
keystream block i = HMAC-SHA256(key = enc, counter (8 bytes, big-endian) ‖ i (4 bytes, big-endian))    i = 0, 1, …
ciphertext        = plaintext XOR keystream
tag               = first 16 bytes of HMAC-SHA256(key = mac, type ‖ counter (8 bytes, big-endian) ‖ ciphertext)
frame             = type ‖ ciphertext ‖ tag
```

A receiver checks the tag before it uses the ciphertext. A frame whose tag is wrong (a wrong key, a lost, repeated or
reordered frame, a changed type byte) ends the connection.

### Messages

A message is one JSON object. What is sealed is a JSON document: one message, or a JSON array of messages that the
receiver handles in order exactly as if each had arrived alone (elements that are not objects are skipped). A sender
puts everything it has waiting into one document, so that a transport that makes it wait (the relay's budget) carries
fewer, fuller frames; to a peer that does not list the `batch` capability it sends one message per document. This build puts at most 16 messages in a controller's document and 256 in a host's, and closes
a document once it holds 262,144 characters. The host's first `state` may arrive in an array, with deltas after it.

Before sealing, the document gets one leading byte that says how it is packed:

| Byte | Body |
|---|---|
| 0 | The JSON as UTF-8 |
| 1 | Raw DEFLATE (RFC 1951, no zlib header) of the JSON as UTF-8 |

A receiver accepts both and ends the connection on any other value. This build deflates a document of 512 bytes or
more when that is smaller.

The packed document is cut into chunks of at most 131,072 bytes. Each chunk is one sealed frame: type 3 for every
chunk but the last, type 2 for the last. A document is at most 16 MiB unpacked.

### What a stranger gets

After the hello, every byte in both directions is sealed, on the local network and on the relay alike. There is no
plaintext mode and no switch that turns sealing off.

A host answers a new connection with its hello and nothing more until the peer has sent a hello and one sealed message
that opens. A peer that has not done so within 5 s, or that sends anything that does not open, is dropped without a
message: no state, no device name, no error text.

## Session

After its hello the controller sends `hi`. The host answers the first sealed message with `state`, or with `taken` and
nothing more ([One controller at a time](#one-controller-at-a-time)). The handshake up to the `hi` has 1.5 s on the
local network and 10 s on a relay stay; the first `state` then has 292 s of its own, on either transport: the largest
document a peer accepts (16 MiB) at the relay budget's 57,344 bytes a second, so a host's queue of any length gets
through. From then on:

```
controller → host    hi · ping · cmd · sync
host → controller    state · queue · playback · pong · ack · no · taken
```

Every message is an object with a type `t`. What a receiver does with a type, a field or a value it does not know is
in [Compatibility](#compatibility).

### Controller → host

| Message | Fields |
|---|---|
| `hi` | `name`: what the controller calls itself, or null. `id`: what tells the controller apart from the account's other devices, the same on every connection of one install of the app, or null ([One controller at a time](#one-controller-at-a-time)). `caps`: the controller's [capabilities](#capabilities). |
| `ping` | `id`, `t0`: the controller's clock in ms when it sent the ping. |
| `cmd` | `id`: a number unique in the session. `c`: the command. The command's own fields beside them. A `cmd` without `id` is carried out and not answered. |
| `sync` | none. Asks for a fresh `state`. |

### Host → controller

| Message | Fields |
|---|---|
| `state` | `rev`, `now` (the host's clock, ms), `caps` (the host's [capabilities](#capabilities)), `device` `{"name","kind"}`, `queue` (the queue object with `entries`), `playback`, `quality`? (the [video quality](#video-quality) object), `live`? (the [live station](#live-station) object or null), `tone`? and `sleep`? (the [sound](#sound) objects; `sleep` null while neither sleep is armed). |
| `queue` | `rev`, `queue` (the queue object without `entries`), `ops` (absent when the entries did not change). |
| `playback` | `rev`, `playback`. |
| `quality` | `quality`: the whole [video quality](#video-quality) object. No `rev`. |
| `live` | `live`: the whole [live station](#live-station) object, or null once the host follows none. No `rev`. |
| `tone` | `tone`: the whole [tone](#sound) object. No `rev`. |
| `sleep` | `sleep`: the whole [sleep](#sound) object, or null once neither sleep is armed. No `rev`. |
| `pong` | `id` and `t0` echoed from the ping, `now` (the host's clock, ms). |
| `ack` | `id` of the command carried out. |
| `no` | `id` of the command refused, `reason`. |
| `taken` | `by`: the name the controlling device gave in its `hi`, or null. `on`: the name of the device the host itself plays on, when that is why (`by` is null then), else absent. In place of the first `state`, to a controller of another device or to any controller while the host plays on another device; as the last message of a connection a newer one of the same device replaced, or of every connection once the host starts playing on another device. The host closes the connection after it. |

`rev` is a counter of the host. `state` carries its current value; every `queue` and `playback` after it carries the
previous value plus one. A message without `rev` (`quality`, `live`, `tone`, `sleep`) carries all of what it is about and is outside the
count, so a controller that does not know it skips it and stays in step. A controller that gets a delta with any other `rev`, or `ops` it cannot apply, sends `sync`
and skips deltas until the next `state`.

What a command changed is sent before its `ack` or `no`.

A host sends state only to connected controllers. With none connected it reads nothing from its player and encodes
nothing.

### One controller at a time

One device controls a host at a time. Two connections whose `hi` carries the same `id` are one device; a connection
with no `id` is a device of its own. The apps send the ymusic account's install id (`YmusicAccounts.installId`, the
`x-install-id` the service knows), which stays through restarts and sign-ins.

- A controller of another device than the one attached is never attached: the host answers its first sealed message
  with `taken` in place of `state` and closes the connection. It gets no state, and nothing it sends is read.
- A controller of the attached device is attached beside that device's other connections: it came back after its app
  restarted, its network dropped, or it moved between the local network and the relay. The first of them to send
  anything after its `hi` is the one the device runs (a controller pings as soon as its session starts), and the host
  sends the device's other connections `taken`, `by` that one's name, and closes them. A try of the controller's that
  lost to another sends nothing more, so it never closes the one that won. A stale connection never reads the
  `taken`; one that does is another app with the same id (a restored backup, a copied data directory), and stops
  instead of coming back to replace the newer one in turn.
- The host is free again once the device's last connection is gone: the controller left (stopping the music or
  leaving it playing), its connection closed, or it fell silent (the local network's 35 s, the relay's `peer off`). A
  device turned away before then connects like any other.
- While the host plays on another device itself (a computer playing on a TV), nobody controls it: every controller,
  of any device, is answered `taken` with `on`, that device's name, in place of `state`, and closed. A host that
  starts playing on another device while controllers are attached sends each of them `taken` with `on` and closes
  them. Playing on another device is never held back by a controller attached.
- A controller told `taken`, before its first `state` or in a running session, reports `Lost(Taken)` with the names
  `by` and `on` carry, and does not try again: the user picks the device again once the other one has left, or once
  it plays for itself again.

### The queue object

```json
{"id":"q-7","current":12,"loop":"none","shuffle":false,
 "locked":{"queue":false,"order":false,"rate":false},
 "more":{"total":120,"hasMore":true,"loading":false},
 "origin":"playlist",
 "entries":[…]}
```

- `id`: the queue's id, or null.
- `current`: the entry id playing, or null.
- `loop`: `none`, `one`, `all`.
- `locked.queue`: the queue is its owner's (the host follows a live room or station). `locked.order`: loop and shuffle are fixed.
  `locked.rate`: speed is fixed.
- `more`: null when the queue does not grow; else `total` (or null), `hasMore`, `loading`, and `error` `{"code"}`
  (code may be null) when the last page failed.
- `origin`: `unknown`, `library`, `downloads`, `single`, `radio`, `playlist`, `resume`, `link`, `file`.

### Entries

```json
{"id":12,"kind":"yt","videoId":"…","title":"…","artist":"…","thumb":"https://…",
 "duration":"3:41","durationMs":221000,"live":true,"channelUrl":"…"}
{"id":13,"kind":"local","title":"…","subtitle":"…","thumb":"https://…","durationMs":221000,"videoId":"…"}
```

- `kind` `yt`: a YouTube item, in full. Only `videoId` is required.
- `kind` `local`: a file on the host, as a display row: `title`, and when known `subtitle`, `durationMs`, `thumb` (only
  an http(s) url) and `videoId` (the YouTube video the file was downloaded from). Its path never crosses.
- A controller shows a `kind` it does not know as a display row too.

A display row can be jumped to, moved and removed. It cannot be sent in a command.

In commands an entry is the same object without `id`, and only `kind` `yt` is accepted. A controller sends its own
local file as `yt` when it knows the file's `videoId`; otherwise it refuses the command itself (`local_item`) before
sending.

### Entry ids

Every entry of the host's queue has an id, a number. An entry keeps its id while it stays in the queue, through adds,
moves and removes around it and through the queue growing. Replacing the queue gives every entry a new id. No id is
used twice in a host's run.

Commands and ops name entries by id, never by position, so a command made against an older view of the queue still
means the entry the user touched. A command that names an entry no longer there is refused with `unknown_entry`.

In Kotlin the ids are `QueueState.entryIds`, minted by `:player`'s `QueueController`.

### Queue ops

Applied in order to the controller's copy of the entries.

| Op | Fields | Meaning |
|---|---|---|
| `remove` | `ids` | These entries are gone. |
| `move` | `id`, `after` | The entry now sits right after entry `after`; first when `after` is null. |
| `order` | `ids` | All entries, in their new order. |
| `add` | `after`, `entries` | New entries right after entry `after`; first when `after` is null. |

An op that names an entry the controller does not hold, or an op it does not know, cannot be applied: `sync`.

### Playback

```json
{"status":"ready","playing":true,"pos":61250,"at":8812345,"speed":1.0,
 "duration":221000,"seekable":true,"live":false,"volume":1.0,"pitch":1.0,
 "deviceVolume":{"value":9,"max":15},
 "error":{"code":"E60065","retry":true,"message":"…"}}
```

- `status`: `idle`, `loading`, `buffering`, `ready`, `ended`, `error`.
- `playing`: the play intent (play/pause), whatever the status.
- `pos`, `at`: the play-head was `pos` ms when the host's clock read `at` ms.
- `speed`: the rate the play-head moves at.
- `pitch`: the pitch factor, 1 while the speed is locked (`locked.rate`), as `speed` is then.
- `volume`: the player's own, a share of the device's.
- `deviceVolume`: the device's system media volume, 0 to `max`; only from a host that lists `device-volume`.
- `duration`: ms; absent when unknown and for a live stream.
- `error`: present with status `error`. `message` only when the host has a user-facing one.

**The play-head is never streamed.** It moves only while `status` is `ready` and `playing` is true; then the
play-head at host time `T` is `pos + (T − at) × speed`, capped at `duration`. Otherwise it is `pos`. The host sends a
new `playback` when any field but `pos`/`at` changes, and when the real play-head is more than 1,000 ms from what the
last message predicts (50 ms while it is not moving, so a seek while paused is seen). For a live stream only the
other fields are sent.

**Clock.** The host's clock is any monotonic millisecond clock; only differences matter. The controller estimates
`offset = host clock − own clock` from pings: for a pong received at `t1`, `offset = now + (t1 − t0) / 2 − t1`. It
keeps the last 6 samples and uses the one with the shortest round trip. A sample more than
`max(500 ms, both round trips)` from that one means a clock stood still: the samples start over. Until the first pong
it uses `state.now − (its clock when the state arrived)`. It pings 3 times 250 ms apart when a session starts, then
every 10 s. A controller that has heard nothing for 25 s treats the connection as broken.

### Video quality

```json
{"options":[{"id":"zero","label":"Audio-only"},{"id":"auto","label":"Auto"},{"id":"hd720","label":"720p"}],
 "actual":"hd720","preferred":"auto"}
```

- `options`: what the host's player offers for the current item, in its order. Empty when it offers no choice (no
  item, or one without a picture); the controller then shows no quality control.
- `actual`: the id playing now. `preferred`: the id chosen (`auto` when none was).
- `zero` is audio only and `auto` is the host's own choice; a controller names those two in its own language and
  shows `label` for the rest.
- The host sends `quality` when any of it changes, and in every `state`. An absent object is no options.
- The `quality` command picks one for the host's player, as its own quality menu does; the host keeps the choice as
  its own setting. The controller's selection moves when the host reports it.

### Sound

```json
{"eq":[0.0,0.0,2.5,0.0,0.0,0.0,0.0,0.0,-1.0,0.0],"bass":3.0,"virtualizer":1.0,"preamp":0.0,"inApp":true}
{"ms":598000,"at":8812345}
{"afterCurrent":true}
```

- `tone` (the first): every host has the same tone model, so no band layout crosses the wire. `eq` is the ten
  equalizer bands in dB, lowest first; `bass` the bass boost in dB, `virtualizer` the stereo width (1 is none),
  `preamp` the preamp in dB. A preset is a band curve, sent as `eq`. The host keeps each in its own range and reports
  what it applied.
- `inApp`: false while the host's own sound effects are bypassed for the system's, its own setting that a controller
  shows and never changes. The values stay and are still reported.
- `sleep` (the other two): a timer with `ms` left when the host's clock read `at`, or the end of the current song. The
  host runs it, pauses when it is due, and arming one sleep disarms the other. Not streamed: the time left at host
  time `T` is `max(0, ms − (T − at))`.
- The host sends `tone` when any of it changes, `sleep` when a sleep is armed or disarmed or the time left is more than
  1,000 ms from what the last one predicts, and both in every `state`. An absent `tone` is the flat one, an absent
  `sleep` none.
- A host keeps what a controller sets as its own settings, as its own sound menu does.

### Live station

A host with the `live` capability follows live stations for its controller: the host joins the station and plays it
against the station's service itself, in sync; the controller never plays. The object is what the host follows now:

```json
{"room":"s42","outOfSync":false,
 "play":{"videoId":"dQw4w9WgXcQ","seq":412,"startsAt":1766300000000,"duration":221000,"skipStart":4000,"skipEnd":9000},
 "failure":{"seq":412,"code":"E60065","retry":true,"message":"…"}}
```

- `room`: the station's id. The object is null while the host follows no station; a voting room is not reported.
- `outOfSync`: the host goes its own way through the station's playlist (after a pause, a seek, a skip or a pick)
  until it is told to sync.
- `play`: the station's play the host's player is on, with the intro and outro it skips; absent on a song that is not
  the station's play. `startsAt` is the station service's clock, epoch ms.
- `failure`: the station's play the host could not play, until the station plays a later one; `message` as in
  `playback.error`.
- The host sends `live` when any of it changes, and in every `state`. The queue, the play-head and the locks of a
  followed station travel as ever: its queue is the station's playlist, `locked.queue` and `locked.rate` are true.

What a controller does with a followed station:

- `liveJoin` makes the host follow a station from its live position, in sync, whatever it played before.
- `pause`, `seek`, `next`, `prev` and `jump` are the usual commands and are not refused `locked`: the host takes them
  the way its own controls do, which leaves sync (`outOfSync` true). A `jump` to the live song syncs again.
- `liveSync` goes back to the live song at its live position.
- `livePick` plays one song of a station from its start, out of sync, following the station if the host did not.
- `setQueue` and `clear` leave the station (the host plays the new queue, or nothing). `add`, `remove`, `move` and
  `offer` stay `locked`: nobody edits a station's queue.

Nothing above is shown by the controller before the host reports it.

### Commands

| `c` | Fields | Refused when |
|---|---|---|
| `play`, `pause`, `stop` | | never |
| `seek` | `pos` ms | `locked` (queue, but for a followed [station](#live-station)), `not_seekable`, `bad_request` |
| `next`, `prev` | | `locked` (queue, but for a followed station) |
| `jump` | `entry` | `locked` (queue, but for a followed station), `unknown_entry` |
| `loop` | `mode`: `none`, `one`, `all` | `locked` (order), `bad_request` |
| `shuffle` | `on` | `locked` (order), `bad_request` |
| `add` | `entries`, `place`: `end` (default), `next` (after the current one), `head`, `after` with `entry` | `locked` (queue), `unplayable`, `unknown_entry`, `bad_request` |
| `remove` | `entries`: ids | `locked` (queue), `unknown_entry` (none of them is there), `bad_request` |
| `move` | `entry`, and either `after` (id, or null for first) or `place`: `next`. Or `entries` (ids) with `after`: the block, in the order given, right after `after`. | `locked` (queue), `unknown_entry`, `bad_request` |
| `setQueue` | `entries`, `start` (index into `entries`), `pos` ms, `play`, `queueId`?, `source`?, `origin`?, `keep`? | `locked` (queue, but for a followed station), `unplayable`, `bad_request` |
| `offer` | as `setQueue`, without `queueId` | `busy`, `locked` (queue), `unplayable`, `bad_request` |
| `clear` | | `locked` (queue, but for a followed station) |
| `loadMore` | | never |
| `volume` | `value` 0 to 1 | `bad_request` |
| `deviceVolume` | `value`: whole, 0 to `playback.deviceVolume.max` | `bad_request`, `unknown_command` (the host lists no `device-volume`) |
| `speed` | `value` 0.25 to 4 | `locked` (rate), `bad_request` |
| `quality` | `value`: `auto`, `zero` or an id of `quality.options` | `bad_request` (an id the host does not offer now) |
| `pitch` | `value` 0.5 to 2 | `locked` (rate), `bad_request` |
| `tone` | any of `eq` (ten entries: dB −12 to 12, or null for a band left as it is), `bass` −12 to 12, `virtualizer` 0 to 2, `preamp` −12 to 12 | `bad_request` (none of them, or one out of range: nothing is set) |
| `sleep` | `ms` 1 to 86,400,000; null or absent disarms both sleeps | `bad_request` |
| `sleepAfterCurrent` | `on` | `bad_request` |
| `liveJoin` | `room`: a station's id. `ifIdle`?: true to join only while the host plays nothing of its own | `busy` (with `ifIdle`), `bad_request` (not a station) |
| `liveSync` | | `not_live` (the host follows no station) |
| `livePick` | `room`, `video` `{"videoId","title","channel","durationMs"}` | `bad_request` |

- `setQueue.source` is the queue source's resume token (`QueueSource.resumeToken`): the host rebuilds the source from
  it and loads further pages itself. A host that cannot read the token plays the entries sent.
- `setQueue.keep` is the entry id the controller saw playing, its `start` entry being that same song (Start radio on
  the song playing now). While that entry is still the host's current one, the host keeps it playing as it is
  (`Player.setQueueAround`: `pos` and `play` unused, the entry keeps its id) and only the rest of the queue is
  replaced, as a new queue; otherwise the command is a plain `setQueue`.
- `setQueue` and `add` take at most 5,000 entries. Entries the host cannot play are dropped; a command left with none
  is `unplayable`. A controller keeps to it: a longer `setQueue` or `offer` carries the 5,000 entries around the one to
  play (`start` counts from the first one sent), and a longer `add` goes as several `add` commands of at most 5,000
  that land in the entries' order: to the end first chunk first, to one place (`head`, `next`, `after`) last chunk
  first.
- `move` with `entries` skips ids that are gone; it is `unknown_entry` when none is left or `after` is gone. A range
  move is this one command; to a host without `move-block` it is one `move` per entry, each after the one before.
- After a command it carried out, a host tells its owner (`RemoteHost.onPlayTaken`) when the command put a song up:
  always for `setQueue`, `offer`, `jump`, `liveJoin` and `livePick`; for `next` and `prev` when there was a current
  entry; for `play` when playback was stopped or had ended on an entry; for any other command only when the current
  entry is another one after it. `pause`, `seek`, `volume`, `deviceVolume`, `speed`, `pitch`, `tone`, the sleeps, `loop`, `shuffle` and edits that leave the
  current entry are not that.
- `offer` is what a controller sends once when it connects from its own playback: its own queue, current index and
  position; a controller that switches to this host from another one it played on sends none. The host
  decides. While it plays (it has a current item and `playWhenReady` is true) it keeps its queue and refuses with
  `busy`; otherwise it takes the offer exactly as a `setQueue` with `play` true. A controller with an empty queue, or
  whose current item is a file of its own, offers nothing; its other device-only entries are left out. Either way the
  controller then shows what the host reports. To a host that already follows a station nothing is offered, and a
  controller that itself followed a station offers that instead: `liveJoin` with `ifIdle`, on the same terms.
- `stop` keeps the queue. `clear` empties it.
- A controller has one `seek`, one `volume`, one `deviceVolume`, one `speed`, one `pitch` and one `tone` on its way at a time; only the
  newest of each field made meanwhile follows: a `tone` made while one waits is merged into it, each field it carries
  replacing the waiting one's and each null band keeping the waiting one's. A dragged slider costs a few frames. Any other command goes out after the one waiting, so the host gets
  every command after those made before it: two seeks and a `next` made in one round trip arrive as seek, seek,
  `next`.

A controller never shows the outcome of a command before the host reports it: the play button turns to pause when
the host's state says `playWhenReady`, a seek moves the play-head when the host's progress does, and a command that
gets no answer leaves everything on the host's last state.

Refusal reasons: `locked`, `unknown_entry`, `unknown_command`, `bad_request`, `unplayable`, `not_seekable`, `busy`
(an `offer`, or a `liveJoin` with `ifIdle`, to a host that is playing), `not_live` (a `liveSync` to a host that
follows no station), `failed` (the host threw while carrying it out). A controller treats a reason it does not know as
`failed`. Two more are never sent, only raised by `RemotePlayer`: `local_item` and `not_connected`.

## Compatibility

A phone and a TV update at different times. Two builds of any two versions must connect and work, each using what
both have; when they cannot, the user is told which device to update. Three mechanisms, each with one job.

### Wire version

`v` (hello) and `proto` (device record) are one number: the generation of the wire itself. It covers what a peer
must parse before any message can be read: the frame types, the hello's `v`, `min`, `role`, `nonce` and `pub`, the
key derivation and its label, the sealing, the chunking, and the two packing bytes. It goes up only for a change a
peer of the older generation cannot parse at all. A new message, command, field or behaviour never raises it.

- Every build speaks a range, `min` to `v`, and states both in its hello and its record (`protoMin`, `proto`).
- The session runs at the lower of the two `v`. A build that speaks several versions follows that one's rules for
  everything in the list above.
- No common version (`min` of one above `v` of the other): each end sees it from the other's hello and closes; no
  sealed frame is sent. A controller reports it as `Lost(UpdateDevice)` when the host is the old one and
  `Lost(UpdateThis)` when it is itself, and the app says "Update YMusic on <device>" or "Update YMusic on this
  phone". A host only logs it.
- A controller reads the same from the record before it connects (`RemoteDevice.versionGap`): the picker says it on
  the device's row and the device is not dialled.
- This build is `min` 1, `v` 1. The service stores `proto` today; it has to store and list `protoMin` before any
  build raises its `min`, or controllers learn of the gap from the hello only.

### Capabilities

Everything above the wire is a capability: a stable name a build lists when it can do the thing. A controller lists
its own in `hi` (`caps`), a host in every `state` (`caps`). A feature is used only with a peer that lists it. A list
that is absent is empty, a name a build does not know is ignored, and a name is never renamed or reused. Nothing
branches on a version number for a feature.

| Name | Listed by | Means | Without it |
|---|---|---|---|
| `batch` | both | Reads a document that is an array of messages. | The peer sends one message per document. |
| `offer` | host | Takes the `offer` command. | The controller offers nothing and shows the host's queue. |
| `move-block` | host | Takes `move` with `entries`. | The controller sends one `move` per entry. |
| `volume` | host | Takes the `volume` command and reports `playback.volume`. | The controller sends no volume and leaves the volume keys to its own system. |
| `device-volume` | host | Takes the `deviceVolume` command and reports `playback.deviceVolume`. An Android TV whose volume is not fixed lists it. | The volume keys stop at the player's own maximum. |
| `quality` | host | Takes the `quality` command and reports [`quality`](#video-quality). | The controller shows no quality control. |
| `sound` | host | Takes `pitch`, `tone`, `sleep` and `sleepAfterCurrent`, and reports `playback.pitch`, [`tone` and `sleep`](#sound). | The controller shows no pitch, equalizer or sleep timer. |
| `live` | host | Reports [`live`](#live-station), takes `liveJoin`, `liveSync` and `livePick`, and lets a followed station be steered and left. | The controller plays no station there: it says so, and a station the host follows by itself stays `locked`. |

What is not in the table is part of every build and needs no capability: the seven host messages (`state`, `queue`,
`playback`, `pong`, `ack`, `no`, `taken`), the four controller messages, the four queue ops, and the commands `play`, `pause`,
`stop`, `seek`, `next`, `prev`, `jump`, `loop`, `shuffle`, `add`, `remove`, `move` (one entry), `setQueue`, `clear`,
`loadMore` and `speed`.

A new feature that needs the peer to do something gets a capability and a stated behaviour without it. One the peer
may simply skip (a new field, a new host message) needs none.

### What every receiver tolerates

These hold for every build from the first, so that the rules above are enough:

- **Fields.** A field a receiver does not know is ignored, in the hello, in every message, in every nested object and
  in the service's answers.
- **Message types.** A message whose `t` a receiver does not know, or that has none, is skipped; each such type is
  logged once per connection. The session goes on.
- **Commands.** A host answers a command it does not know with `no` / `unknown_command`. A command it knows with a
  value it does not (`loop` with a new mode, `add` with a new `place`) is `bad_request`; a command whose entries are
  all of a kind it cannot play is `unplayable`, and entries of such a kind among others are dropped. None of these
  ends the session.
- **Values a controller reads.** An unknown `loop` is `none`. An unknown `origin` is `unknown`. An unknown playback
  `status` shows as idle. An entry of an unknown `kind` is a display row. A refusal `reason` it does not know is
  shown as "couldn't do that". A device `kind` it does not know is a plain device. A relay close code it does not
  know is a broken socket, tried again.
- **Queue ops.** A controller that gets an op it does not know asks for a `state`, which is always complete. A host
  therefore sends a new op only to a controller that lists a capability for it.
- **Service.** In `devices`, an entry without `id` is skipped, an unknown `kind` is listed as a plain device, and an
  entry this build cannot connect to (no 32-byte `key`, no `proto`) reads as offline. In `want`, an entry without
  `pair` is skipped. A refusal reason this build has no words for is shown as an error code.
- **Nothing is renamed, removed or given a new meaning.** A message, field, command, reason or capability that
  shipped keeps its name and its meaning for as long as a build that uses it is in use. A replacement gets a new
  name, and the old one is still served.

What still ends a connection belongs to the wire version: a frame type other than 1, 2 or 3, a frame that does not
open, a hello without a usable `v`, `role`, `nonce` or `pub`, a packing byte other than 0 or 1, and a document over
16 MiB.

## State machines

**Host, per connection**

1. Send hello. Wait up to 5 s for the peer's hello and a first sealed message. Otherwise close, silently.
2. This device plays on another: send `taken` with `on` and close. A controller of another device is attached: send
   `taken` and close. Otherwise attached: list the controller, send `state`. Start watching the player if this is the
   first controller.
3. Serve `ping`, `sync`, `cmd`; broadcast deltas. One writer sends them, batched. A controller 1,024 messages behind
   is dropped. At the first document after the `hi`, send this device's other connections `taken` and close them.
   Once this device plays on another, send every connection `taken` with `on` and close them.
4. Detach when the pipe ends. Stop watching the player when it was the last.

**Controller, per connection**

1. Send hello, read the host's, send `hi` (within 1.5 s on the local network, 10 s on a relay stay), wait up to 292 s
   for the first `state`. A frame that does not open, or a handshake that fails, is `Lost(Refused)` with code E95006.
   A pipe that ends before the host's hello is not that: the host went away, and the try counts as unreachable. Two
   hellos with no version in common are neither: `Lost(UpdateDevice)` or `Lost(UpdateThis)`, without a code. `taken`
   before the first `state` ends every try at once: `Lost(Taken)`, without a code, carrying `by` and `on`.
2. Running: apply `state` / `queue` / `playback`, answer nothing, ping. One writer sends everything (commands, pings,
   `sync`), batched; the reader never waits on the pipe.
3. A gap in `rev` or unappliable `ops`: send `sync`, skip deltas until `state`.
4. Ends when the pipe ends or 25 s pass in silence, or at `taken`: `Lost(Taken)`, carrying `by` and `on`, not tried
   again.

**Controller, the connection (`RemoteDevices.connection`)**

```
Off ─ connect ─► ConnectingLan ─ a local address wins ─► ConnectedLan
                      │ no local address answered in 1.5 s
                      ▼
                WaitingForDevice ─ the host joins the pair ─► ConnectedRelay
                      │ 40 s without it, or the service has no record
                      ▼
                   Lost(reason) ─ after retryInMs, from the device's fresh record ─► ConnectingLan
```

- The local addresses and the relay are tried at the same time; the first finished handshake wins and the rest are
  dropped. A device without `lan` starts at `WaitingForDevice`.
- A connection that breaks becomes `Lost(Dropped)` and is tried again after 0.25 to 0.5 s; each failed try doubles
  the wait, up to 30 s. Every try reads the device's record again: a restarted device has a new key.
- A relay session that broke first goes back to its pair (for 60 s, waiting 5 s for the host), then asks for a new one.
- `Lost` reasons: `Dropped`, `Unreachable`, `DeviceOff` (no live record), `Refused` (the handshake failed),
  `UpdateDevice` and `UpdateThis` (no wire version in common, and which end is the old one), `Taken` (another device
  controls it, `controller` that one's name, or it plays on another device itself, `playingOn` that one's name;
  `retryInMs` 0: it is not tried again, and the relay request is withdrawn). A device whose record
  already names no common version is not dialled at all; either way it is looked at again every 15 to 30 s.
- While `Lost` the last state stays on show, the play-head stands still and commands are refused `not_connected`.
- `leave(stopPlayback = true)` sends `stop` then `clear` and waits up to 2 s for their answers, so the host ends
  stopped with an empty queue (a voting room's queue refuses the `clear` and stays, stopped); `false` lets the host play on.
  `connect(device, stopPlayback)` does the same to the device it leaves before it dials the next, and `connection`
  goes from the one to the other without passing `Off`.

## Budget

Measured on the JVM with a 1,000-entry queue of realistic rows (random 11-character video ids, signed ytimg
thumbnail urls, mixed-script titles):

| | |
|---|---|
| `state` as JSON | 379,678 bytes |
| Deflated and sealed | 87,389 bytes, one frame: 8.3% of the relay's 1 MiB per 10 s |
| Encode, deflate, seal on the host | 9 ms, 5 ms, 5 ms |
| Open, inflate, parse, decode on the controller | 5 ms, 15 ms |
| Moving one entry | one `move` op, 32 bytes of JSON |
| Steady playback | no deltas; one `ping` and one `pong` per 10 s, 50 to 65 bytes each |

Through the real relay (ymix-server's devices hub on loopback), the same queue, frames counted per side:

| | Controller sent | Host sent |
|---|---|---|
| Connecting: hello, `hi`, `state`, the clock's 3 pings | 5 frames, 0.4 KB | 5 frames, 88 KB |
| 300 `seek` and 100 `volume` in one burst | 4 frames | 5 or 6 frames |
| 40 `next` in one burst | 3 frames | 33 to 50 frames, 7 to 10 KB |
| 150 `jump` in one burst | 11 frames | 16 to 31 frames, 5 to 9 KB |
| A range of 100 entries moved | 1 frame | 1 frame, 2 KB |
| A 1,000-entry `setQueue`, 3 times in a row | 3 frames, 252 KB | 6 frames, 270 KB |
| Worst 10 s of all of the above run back to back | 22 frames, 256 KB | 78 frames, 288 KB |

Sent one message a frame and with no budget, the 150 `jump` burst is more than 200 frames from the host inside
10 s, and the relay closes its socket with 4429.

## Platforms

| | Listener | Local client | Relay client | Key exchange |
|---|---|---|---|---|
| JVM desktop | `java.net` | `java.net` | yes | JCA `EC` / `ECDH` |
| Android | `java.net` | `java.net` | yes | JCA `EC` / `ECDH` |
| iOS, macOS native | none | none | yes | Security framework (`SecKey`) |

P-256 is used because every target has it at the app's minimum OS versions. X25519 is not: Android's platform
provider has it from API 33 only, and Apple's Security framework offers NIST curves only.

The frame cipher is the same HMAC-SHA256 construction as `commonUi`'s `DeviceLink`; the two copies are separate.

## Logging and errors

Every connection logs through its own fork of the `Logger` handed to `RemoteDevices` (`remote-play` →
`control` / `publish` → `controller`), with the device id, transport and connection number as properties. Codes:
E95001 to E95005 for service answers off the contract, E95006 for a failed handshake, E95007 (minted in `commonUi`'s
`RemotePlayMode`) for a device list that failed with no code of its own; `remote:<reason>` for the
service's own refusals.
