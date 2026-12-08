# `:androidApp`

Module detail for the one-line summary in the root [`AGENTS.md`](../AGENTS.md) — read this before working inside the module.

- **What it is** — the Android product shell: plain AGP 9 application module booting the same shared `App` over ExoPlayer + MSE YouTube. The WebView is the login browser and the cookie store (`WebViewCookieJar` wraps `CookieManager`). Settings → Link devices scans a desktop QR (Play services code scanner, no CAMERA permission), confirms a matching code, unlocks with PIN/biometric, and POSTs the encrypted jar.
  - **`com.android.application` cannot combine with the KMP plugin since AGP 9** — plain layout `src/main/`, built-in Kotlin, `org.jetbrains.compose` plugin applied for dependency substitution.

- **Version code** — the installed versionCode is 10000 + `ymusic.versionCode` (10036 for base 36). Everything
  that compares or reports a version uses the base code, `BuildConfig.BASE_VERSION_CODE`: the updater against the
  update manifest, `x-app-ver`, `versions.app` for the engine bundles, Sentry's dist, Settings › Versions.
  `checkVersionCodeReads` (before every build) fails on any `BuildConfig.VERSION_CODE` in the app's sources.

- **Billing (ymix store)** — `PlayStoreBilling` is commonUi's `StoreBilling` over the Google Play Billing Library
  (`Libs.Google.playBilling`), handed to `AppGraph.storeBilling` when the build has a ymix service (`ymix.url`). It only talks to Play: prices for the service's product
  ids (`queryProductDetailsAsync`, the plain base plan for each subscription: the monthly coffees), `launchBillingFlow` over the resumed
  activity with `setObfuscatedAccountId` (sha256 hex of the ymusic account id, `YmixStore.obfuscatedAccountId`),
  `PurchasesUpdatedListener` → `StoreUpdate`s, and `queryPurchasesAsync` (INAPP + SUBS) for what Play still holds. It
  never consumes or acknowledges: commonUi's `YmixPurchases` hands every paid purchase to `POST /v1/billing/google`
  and the server consumes / acknowledges it. `YmixPurchases.recheck()` runs on sign-in and in
  `AppGraph.onReturnedToForeground` (MainActivity.onStart), re-posting unconsumed packs and unacknowledged
  subscriptions (Play refunds them after 3 days); a PENDING purchase waits for Play's next update. An acknowledged
  subscription carrying another account's hash, or a 409 `purchase_other_account`, offers "Move it to this account"
  on the Buy me a coffee page (re-post with `reattach`). The drawer's Buy me a coffee is commonUi's in-app page
  (`CoffeeScreen`); the Support Development app ([`SupportApp`]) only unlocks YMusic's legacy premium. The client connects to Play on first use, so a user who never
  opens the store or signs in never binds the billing service. Play errors: billing unavailable / feature not
  supported → `store:play_unavailable`, network-ish → `network`, anything else E94010; a product Play has no
  details for → E94011. Testing a real purchase needs a Play listing and a license tester.

- **Home-screen widgets** — `PlayerWidgets` (Small / Compact / Large / Square, plain `RemoteViews`): live from `player.status × queue` once the graph is up; with an empty queue they show the newest "Play again" session and Play resumes it (`PlaybackService.playOrResume`); the play button sends the explicit Play/Pause its icon shows, never a toggle. Blur, palette and rounded crops are baked into bitmaps (RemoteViews can't), and the last track + its art are snapshotted to `filesDir/widget` so a refresh in a dead process still renders. Buttons are foreground-service starts of `PlaybackService` (a tap may revive the process).

- **Folder pick** — the system tree picker (SAF `content://`). Where there is none (Android TV resolves it to `frameworkpackagestubs`, which only toasts): up to Android 10, `MainActivity.pickFolderByPath` asks for READ+WRITE_EXTERNAL_STORAGE and browses volume paths in `PathFolderPickerDialog`, yielding a `file://` folder; from Android 11, the YMusic Files helper ([android-saf](https://github.com/ymusic-io/android-saf), holds All files access) picks and returns an ordinary SAF tree. YMusic never downloads or installs it: `features.safHelperPackage` / `safHelperUrl` / `safHelperMinVersion` name it (built-in defaults `io.ymusic.android.saf`, the android-saf releases page, 1; the remote config may override them, `""` switches it off), and the user installs it from that link. `StorageCompanion` only checks it is installed and signed with YMusic's key. A download-location pick asks both fallbacks for a writable folder (`io.ymusic.android.saf.extra.WRITABLE` for the helper): "Use this folder" stays off on a folder that fails `canWrite()`. Every pick logs the folder it returned under `folder-pick`.

- **Share targets** — `ShareActivity` behind the `.SharePlay` / `.ShareDownloadMp3` / `.ShareDownloadM4a` / `.ShareDownload` aliases. Play and Download (options dialog) forward the link to `MainActivity`. MP3 / M4A run commonUi's `quickDownloadLink` in the app scope and answer with a Toast, never opening the app; it falls back to `MainActivity` wherever App would show something (folder picker, re-download confirm, MP3 without ffmpeg, a link that isn't a video). Until that answer the activity stays up, invisible (window alpha 0, not touchable, so touches reach the app below): only a visible app may start the download's foreground service and the fallback activity.

- **compileSdk** — 37.1 (Compose Multiplatform 1.13 demands it; okhttp 5.5 needs 37 for app modules).

- **Not wired yet** — media store/SAF scanner.
