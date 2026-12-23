# `:androidApp`

Module detail for the one-line summary in the root [`AGENTS.md`](../AGENTS.md) — read this before working inside the module.

- **What it is** — the Android product shell: plain AGP 9 application module booting the same shared `App` over ExoPlayer + MSE YouTube. The WebView is the login browser and the cookie store (`WebViewCookieJar` wraps `CookieManager`). Settings → Link devices scans a desktop QR (Play services code scanner, no CAMERA permission), confirms a matching code, unlocks with PIN/biometric, and POSTs the encrypted jar.
  - **`com.android.application` cannot combine with the KMP plugin since AGP 9** — plain layout `src/main/`, built-in Kotlin, `org.jetbrains.compose` plugin applied for dependency substitution.

- **Version code** — the installed versionCode is 10000 + `ymusic.versionCode` (10036 for base 36). Everything
  that compares or reports a version uses the base code, `BuildConfig.BASE_VERSION_CODE`: the updater against the
  update manifest, `x-app-ver`, `versions.app` for the engine bundles, Sentry's dist, Settings › Versions.
  `checkVersionCodeReads` (before every build) fails on any `BuildConfig.VERSION_CODE` in the app's sources.

- **Billing (ymix store)** — YMusic isn't on Google Play, so it sells through the **Support Development app**
  ([`SupportApp`], `com.kdev.ymusic.support`, a paid Play app). `SupportStore` is commonUi's `StoreBilling` over its bridge,
  handed to `AppGraph.storeBilling` (used only while remote config names a ymix service, `features.ymixUrl`):
  - the provider `com.kdev.ymusic.support.bridge`, `call()` through an unstable client: `license` (Play's signed word that
    the Google account owns the app, for Claim Premium), `prices` (by product id) and `purchases` (what Play still holds);
  - `com.kdev.ymusic.support.bridge.PurchaseActivity`, started for a result from the resumed MainActivity
    (`startPurchase`): Play's sheet over YMusic, the purchase tagged with the ymusic account's hash
    (`YmixStore.obfuscatedAccountId`). A cancelled result says nothing, so `YmixPurchases` rechecks.

  Both answer only `io.ymusic.android` signed with YMusic's release key; a debug YMusic needs a debug build of that app.
  `StoreBilling.app` is READY when the provider is there, OUTDATED when the app is installed without it (too old, or
  turned off), MISSING otherwise, looked up again on every resume. The store treats OUTDATED as MISSING; the claim
  asks to update it. Nothing is ever consumed or acknowledged here: commonUi's `YmixPurchases`
  hands every paid purchase to `POST /v1/billing/google` and the server consumes / acknowledges it.
  `YmixPurchases.recheck()` runs on sign-in and in `AppGraph.onReturnedToForeground` (MainActivity.onStart), re-posting
  unconsumed packs and unacknowledged subscriptions (Play refunds them after 3 days); a PENDING purchase is picked up by a
  later recheck. An acknowledged subscription carrying another account's hash, or a 409 `purchase_other_account`, offers
  "Move it to this account" on the Buy me a coffee page (re-post with `reattach`). The installed app also unlocks YMusic's
  legacy premium. Errors: billing unavailable / not supported / Play not there → `store:play_unavailable`, network-ish → `network`,
  no such product → E94011, any other Play answer → E94010, the bridge gone or refusing → E94013, no license answer →
  E94014. Testing a real purchase needs the products in that app's Play listing and a license tester.

- **Home-screen widgets** — `PlayerWidgets` (Small / Compact / Large / Square, plain `RemoteViews`): live from `player.status × queue` once the graph is up; with an empty queue they show the newest "Play again" session and Play resumes it (`PlaybackService.playOrResume`); the play button sends the explicit Play/Pause its icon shows, never a toggle. Blur, palette and rounded crops are baked into bitmaps (RemoteViews can't), and the last track + its art are snapshotted to `filesDir/widget` so a refresh in a dead process still renders. Buttons are foreground-service starts of `PlaybackService` (a tap may revive the process).

- **Folder pick** — the system tree picker (SAF `content://`). Where there is none (Android TV resolves it to `frameworkpackagestubs`, which only toasts): up to Android 10, `MainActivity.pickFolderByPath` asks for READ+WRITE_EXTERNAL_STORAGE and browses volume paths in `PathFolderPickerDialog`, yielding a `file://` folder; from Android 11, the YMusic Files helper ([android-saf](https://github.com/ymusic-io/android-saf), holds All files access) picks and returns an ordinary SAF tree. YMusic never downloads or installs it: `features.safHelperPackage` / `safHelperUrl` / `safHelperMinVersion` name it (built-in defaults `io.ymusic.android.saf`, the android-saf releases page, 1; the remote config may override them, `""` switches it off), and the user installs it from that link. `StorageCompanion` only checks it is installed and signed with YMusic's key. A download-location pick asks both fallbacks for a writable folder (`io.ymusic.android.saf.extra.WRITABLE` for the helper): "Use this folder" stays off on a folder that fails `canWrite()`. Every pick logs the folder it returned under `folder-pick`.

- **Share targets** — `ShareActivity` behind the `.SharePlay` / `.ShareDownloadMp3` / `.ShareDownloadM4a` / `.ShareDownload` aliases. Play and Download (options dialog) forward the link to `MainActivity`. MP3 / M4A run commonUi's `quickDownloadLink` in the app scope and answer with a Toast, never opening the app; it falls back to `MainActivity` wherever App would show something (folder picker, re-download confirm, MP3 without ffmpeg, a link that isn't a video). Until that answer the activity stays up, invisible (window alpha 0, not touchable, so touches reach the app below): only a visible app may start the download's foreground service and the fallback activity.

- **Import from YMusic V3** (`AndroidLegacyImportSource`, over commonUi's `LegacyImport.kt`) — reads the data of an installed
  YMusic V3 through its export provider. The apps probed, in order: `com.kapp.youtube.final`,
  `com.kapp.youtube.cast.support.final`, and in a debug build `com.kapp.youtube.dev` (the manifests' `<queries>`). YMusic V3
  installed without the provider is too old: Settings' row asks to update it.
  - **Contract**: authority `<YMusic V3 applicationId>.export`, `content://<authority>/<table>`, `query()` only. There is no
    permission: the provider checks the caller's package and signing certificate and throws `SecurityException` for anyone
    else. It ignores projection, selection and sort order and answers every column; read them by name, a missing column is an
    absent value. Times are epoch ms. *File columns* are `path`, `size` (bytes; null once the file is gone), `duration_ms`,
    `title`, `artist`, `album`, `video_id` (null for a file that isn't from YouTube).

    | Table | Columns |
    |---|---|
    | `info` (one row) | `version` (1), `app_version_code`, `app_version_name`, `storage_granted` (0: the tables of local files are empty), and a row count for each of `yt_history`, `local_history`, `playlists`, `queues`, `search_history`, `sponsorblock_whitelist`, `folders`, `settings` |
    | `yt_history` | `video_id`, `watch_time_ms`, `last_played_at`, `title`, `channel_title`, `channel_url`, `duration_ms` |
    | `local_history` | file columns, `watch_time_ms`, `last_played_at` |
    | `playlists` | `playlist_id`, `name`, `created_at` |
    | `playlist_items` (in order) | `playlist_id`, `position`, file columns |
    | `queues` (newest first) | `queue_id`, `title`, `queue_index`, `queue_size`, `position_ms`, `duration_ms`, `updated_at`, `playlist_token`, `playlist_continuation` |
    | `queue_items` (in order) | `queue_id`, `position`, `type` (`yt` / `local`), file columns, `channel_url`, `live` |
    | `search_history` (newest first) | `query`, `last_searched_at` |
    | `sponsorblock_whitelist` | `video_id` |
    | `folders` | `path`, `kind` (`download` / `included` / `excluded`) |
    | `settings` (only the ones the user set) | `key`, `value`: `theme` (`light` / `dark` / `amoled` / `system`), `enable_pip` (0/1), `sponsor_block` (0/1), `audio_focus` (`apps` / `calls`), `max_cache_mb` |

  - The provider answers from another app, so no value is trusted: ids and settings are checked, times clamped to now.
  - `LibraryFileIndex` (shared with "Import from device") finds a file's Library item by its document id, then by size and
    duration. What the merge does with the rows is in [`commonUi/README.md`](../commonUi/README.md).

- **Backups** — Auto Backup and device transfer carry every setting except `AppSettings.deviceLocalKeys` (the ymusic
  install id, sign-in token and cached account): `PrefsSettingsStore` keeps those in `app_settings_device_local.xml`,
  which `res/xml/backup_rules.xml` (up to Android 11) and `data_extraction_rules.xml` (12+) exclude, so a restored or
  transferred device mints its own id and starts signed out of its ymusic account. Older builds kept these keys in
  `app_settings.xml`, so an upgraded install, or one restored from such a build's backup, still has them there. On open
  they move over only if an earlier build wrote them on this install: the app was updated since its first install and
  the file was last written after it. Otherwise they are dropped: a restore runs right after an install (or an
  unarchive) and gives each restored file a pre-install mtime. A copy already in the device-local file wins.

- **compileSdk** — 37.1 (Compose Multiplatform 1.13 demands it; okhttp 5.5 needs 37 for app modules).

- **Not wired yet** — media store/SAF scanner.
