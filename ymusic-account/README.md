# :ymusic-account

Module detail for the one-line summary in the root [`AGENTS.md`](../AGENTS.md).

The app's own user account, the identity ymix voting needs: a nickname (what everyone sees in ymix: chat, the
thank-you, the blocked list), a private username (only for signing in; only its owner sees it) + password, an optional
email that (once its 6-digit code is confirmed) is the only way to reset a forgotten password, and
the slider captcha the service guards sign-up / log-in with. Server side: `ymusic-server-public`
(`src/routes/account.ts`, `src/routes/captcha.ts`).

- **`YmusicAccountApi` / `HttpYmusicAccountApi`** — the service calls over `KmpHttpClient`, against
  the ymix service at remote config's `features.ymixUrl`. Failure is thrown: `CaptchaRequired(ticket)` for a 428,
  `YmusicAccountRefusal(reason)` for a refusal (its `code` is `account:<reason>` for the reasons this
  build words, E93003 otherwise), a kmpHttp transport failure (= the `network` category), and
  E93001/2/4/5 for answers off the contract.
- **`YmusicAccounts`** — one per ymix service (commonUi's `YmixServices.accounts`; the session outlives it in the settings): the session token and the last
  account in `SettingsStore` (`ymusicAccount.*` keys; on Android left out of backups and device transfers, see
  [`androidApp/README.md`](../androidApp/README.md) § Backups), `state` as a `StateFlow`, and every call made
  with the token. A call answered `unauthorized` signs out; so does a stored token whose cached account can't be read
  (captured, its session ended on the service best effort), so the UI and the calls never disagree on who is signed in. Sign-up / log-in send `x-install-id`, a
  per-install UUID that is deliberately not the telemetry device id; `installId()` hands it to ymix, whose station
  `join` counts a signed-out listener by it.
- **`PasswordHash`** — what `HttpYmusicAccountApi` sends in place of every password, so the password never leaves the
  device: PBKDF2-HMAC-SHA256 (200,000 rounds, one fixed salt), lowercase hex. The service stores a scrypt hash of that.
  The Rust app and the web deletion page must compute the same value.
- **`YmusicAccountRules`** — the service's username / email checks, so the form catches
  mistakes before a captcha is spent, the password's (the app's alone to check), and a nickname's length in Unicode code points
  (`kmpcommon.codePointCount`, the Rust app's `chars().count()`) of its form as the service normalizes it (`accounts/nickname.ts`:
  NFC, ’ as ', each run of space separators one space, trimmed as JavaScript trims; the Rust app's `normalize_nickname` is the
  same). Every other nickname rule is the service's alone; the UI words
  its refusal (`nickname_length` / `_characters` / `_taken` / `_not_allowed`, and `nickname_too_soon` with
  `nextAt`, `YmusicAccountRefusal.nextAt`).

Nickname: required at sign-up, changed with `setNickname` (`PUT /v1/account/nickname`, at most once every 7 days:
`YmusicAccount.nicknameChangeableAt`). A moderator reset leaves `nicknameReset` set until a new one is saved, and
the account page asks for one.

Captcha flow: a guarded call (sign-up, log-in, ymix vote / chat) answers 428 with only an opaque
ticket; the service alone decides who needs a puzzle and how hard. `captcha(ticket)` renders one
puzzle for it (`GET /v1/captcha?token=`), `solveCaptcha` answers a pass token, wrong (another puzzle for
the same ticket) or expired. A ticket allows a few renders; once the service stops rendering it
(404 / 410 / 429, `captcha` → null) the UI repeats the guarded call without a token for a fresh 428.
A sign-up token covers 3 calls in 10 minutes (a refused nickname or `username_taken` → change it, retry, no
second puzzle).

Signing another device in (QR sign-in): the signed-in device calls `createDeviceSession(device, deviceName)`
(`POST /v1/account/sessions/device`, its own bearer token, body `installId` / `platform` / `name` of the other
device, the `YmusicDevice` that device's `device()` gave) and gets a fresh session token that it hands over;
the other device calls `signInWithToken(token)`, which reads the account with it (`me`) and only then stores it.
`endDeviceSession` ends a token that never reached the other device. Refusals follow the contract above:
`unauthorized` signs this device out, `too_many` (more than 10 an hour per account) is worded by the UI, and
`invalid_install` (not a UUID) / `invalid_platform` (1..32 characters) / `invalid_name` (one line of 1..40 code
points, no control characters) are E93003, which the UI prevents by reading a QR that breaks them as invalid.

UI: `commonUi` `YmusicAccountDialog` (Settings › Accounts › ymusic account, shown while the ymix service says ymix
is on, `YmixRoom.enabled`) and `YmusicCaptchaDialog`. The Rust desktop app mirrors both.
