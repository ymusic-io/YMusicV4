# ym-remote-play

YMusicV4's `:remote-play` in Rust: a phone controls a TV's or computer's player among the devices of one ymusic
account. The wire contract of record is YMusicV4's [`remote-play/README.md`](../../../remote-play/README.md); this crate
speaks it byte for byte with the JVM app, so either app's controller drives the other's host.

## Layers

| File | JVM counterpart | What it is |
|---|---|---|
| `protocol.rs` | `Protocol.kt` | Message types, commands, refusals, capabilities, items, queue meta, entry diffs (`QueueOp`), playback facts. |
| `secure_channel.rs`, `key_exchange.rs` | `SecureChannel.kt`, `KeyExchange*.kt` | Hello, P-256 key exchange bound to the record key, HMAC-SHA256 sealing, plain/DEFLATE packing, 128 KiB chunks, batches. |
| `lan.rs` | `Lan*.kt` | 4-byte length framed TCP, the listener on every IPv4 interface, the interface addresses a record lists. |
| `relay.rs` | `Relay.kt` | The relay web socket: one binary message per frame, stays and leaves, close codes, the frame and byte budget. |
| `api.rs` | `RemoteDevicesApi.kt` | `HttpRemoteDevicesApi`: device records, the account's devices, relay pairs; refusals and R34001–R34005. |
| `host.rs`, `live.rs` | `RemoteHost.kt`, `RemoteLive.kt` | `RemoteHost`: snapshot + revisioned deltas to every controller, their commands on the player's thread. |
| `controller_session.rs`, `player.rs` | `ControllerSession.kt`, `RemotePlayer.kt` | One controller connection, and the controlled device as a player. |
| `devices.rs` | `RemoteDevices.kt` | `RemoteDevices`: both ends against the account service: publish/serve, list/connect/leave. |

## The playing end

The app implements `HostPlayer` over its playback (the JVM `Player` the host reads and drives) and `PlayerThread`
(the JVM `playerDispatcher`: a job runs where the player lives, the gpui main thread in `ymusic`). It calls
`RemoteHost::player_changed` whenever the player may have changed; nothing is read while no controller is connected.
It calls `RemoteHost::set_playing_on` with the device its own "Play on TV" plays on (the JVM `playingOn`): while one
is set, every controller is turned away with `taken`, and the attached ones are closed as it is set.
`RemoteDevices::publish` publishes the record every poll, listens on the local network and joins the relay pairs
controllers ask for, until its future is dropped; `unpublish` withdraws the record (signed out, or control no longer
allowed).
In `ymusic`, `remote_play.rs` is that app side (the JVM `RemotePlay`): `Playback` and its live mode behind
`HostPlayer`, published while a ymusic account is signed in and `remotePlay.allowControl` is on.

## The controlling end

`RemoteDevices::list` the account's devices, `connect(device, stop_playback)` one, `leave(stop_playback)` (with
`stop_playback` the device left is told to stop and to empty its queue first; a `connect` goes from it to the next
without passing `Off`); `connection()` watches a `RemoteConnection` (`ConnectingLan`, `WaitingForDevice`,
`ConnectedLan`, `ConnectedRelay`, `Lost { reason, code, retry_in_ms, controller, playing_on }`, `Off`). A host controls one device at a time: `RemoteDevices::new` takes the
`ControllerId` that tells this install apart (the account's install id), and a host another device controls ends the
connection at `Lost { reason: Taken, controller }`, the other device's name, never tried again; a host that plays on
another device itself ends it the same way with `playing_on`, that device's name. `player()` is the device as a `RemotePlayer`: watches for its status, progress, queue, config
(volume, speed, pitch, tone), locks, followed station, video quality and sleep timer (the play-head extrapolated on this device's clock from the host's facts),
`refusals()` for the commands the host refused, and the commands themselves (`set_queue`, `offer`, `play`, `seek_to`,
`move_block`, `set_volume`, `set_eq_band`, `set_sleep_timer` …), which only go out while a session is up.
`close()` ends the controlling end's work for every handle, once its ymix service goes.
In `ymusic`, `remote_play_mode.rs` sends `offer` (or `live_join`) once, when it enters the mode from the computer's own
playback; a TV switched to from another one played on, until the mode is left, is offered nothing and shows what it
plays.

Every future here runs on tokio; nothing blocks the caller's thread.
