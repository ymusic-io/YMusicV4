package io.ymusic.settings

import kotlinx.coroutines.flow.StateFlow

data class StringSetting(val key: String, val default: String)

fun SettingsStore.flow(setting: StringSetting): StateFlow<String> = string(setting.key, setting.default)

suspend fun SettingsStore.put(
    setting: StringSetting,
    value: String,
) = putString(setting.key, value)

/**
 * A multi-value string setting: a set of values kept in one key, newline-joined (values themselves
 * must not contain '\n' — BCP-47 codes, uris, etc. don't). The decoded view preserves insertion
 * order and drops blanks; an empty key reads as the empty set.
 */
data class StringSetSetting(val key: String, val default: Set<String> = emptySet())

private const val SET_DELIMITER = "\n"

fun SettingsStore.flow(setting: StringSetSetting): StateFlow<Set<String>> =
    MappedStateFlow(string(setting.key, "")) { decodeStringSet(it) }

suspend fun SettingsStore.put(
    setting: StringSetSetting,
    values: Set<String>,
) = putString(setting.key, values.joinToString(SET_DELIMITER))

internal fun decodeStringSet(raw: String): Set<String> =
    raw.split(SET_DELIMITER).filter { it.isNotBlank() }.toCollection(LinkedHashSet())

data class BoolSetting(val key: String, val default: Boolean)

fun SettingsStore.flow(setting: BoolSetting): StateFlow<Boolean> = boolean(setting.key, setting.default)

suspend fun SettingsStore.put(
    setting: BoolSetting,
    value: Boolean,
) = putBoolean(setting.key, value)

data class IntSetting(val key: String, val default: Int)

fun SettingsStore.flow(setting: IntSetting): StateFlow<Int> = int(setting.key, setting.default)

suspend fun SettingsStore.put(
    setting: IntSetting,
    value: Int,
) = putInt(setting.key, value)

/** A float setting, kept as its decimal string; an unparsable value reads as [default]. */
data class FloatSetting(val key: String, val default: Float)

fun SettingsStore.flow(setting: FloatSetting): StateFlow<Float> =
    MappedStateFlow(string(setting.key, "")) { it.toFloatOrNull() ?: setting.default }

suspend fun SettingsStore.put(
    setting: FloatSetting,
    value: Float,
) = putString(setting.key, value.toString())

/**
 * The app language, seeded on first ask: a blank read resolves [default], PERSISTS it, and returns
 * it — from then on the key is never blank and is the single source of truth for every reader (the
 * UI and the engine's settings pull alike). Shells call this once before starting the engine.
 */
suspend fun SettingsStore.ensureUiLanguage(default: () -> String): String {
    val held = string(AppSettings.uiLanguage.key, "").value
    if (held.isNotBlank()) return held
    val resolved = default()
    putString(AppSettings.uiLanguage.key, resolved)
    return resolved
}

object AppSettings {
    // The CONTENT locale (YouTube hl/gl) is deliberately absent: it lives in the engine
    // (yt/locale/apply + the engine's own ladder), not in app settings.

    /** The accent color as `RRGGBB`; empty = the default orange. */
    val themeAccent = StringSetting("theme.accent", "")

    /**
     * Whether the media SESSION metadata carries artwork — what the lock screen / system media
     * controls show (the app's own notification always carries the art). The v4 form of legacy's
     * albumArtOnLockScreen ALBUM_ART/ALBUM_ART2 trick.
     */

    /** The Quick download preset, JSON-encoded by the UI; empty = the UI's default preset. */
    val quickDownloadPreset = StringSetting("download.quickPreset", "")

    /** Video caption text size, a multiplier of the default caption font. */
    val captionScale = FloatSetting("captions.scale", 1f)

    /** Video caption text color as `RRGGBB`. */
    val captionTextColor = StringSetting("captions.textColor", "FFFFFF")

    /** Video caption box color as `RRGGBB`, drawn at [captionBackgroundOpacity]. */
    val captionBackgroundColor = StringSetting("captions.backgroundColor", "000000")
    val captionBackgroundOpacity = FloatSetting("captions.backgroundOpacity", 0.55f)

    /** Player cache size limit in MB; 0 = no cache. The cache also leaves the disk's last 100 MB free. */
    val playerCacheMaxMb = IntSetting("playerCache.maxMb", 2048)

    /** UI language override (BCP-47); empty = follow the system locale. */
    val uiLanguage = StringSetting("app.uiLanguage", "")

    /** The main section (Discover / Library / YtMusic) the app reopens on: an AppSection key, blank = none yet. */
    val lastSection = StringSetting("nav.lastSection", "")

    /** The rail's state as the user last toggled it, `true` = expanded; blank = never toggled, the window width decides. */
    val railExpanded = StringSetting("nav.railExpanded", "")

    /** The Discover tab the app reopens on: a DiscoverTab key, blank = none yet. */
    val lastDiscoverTab = StringSetting("discover.lastTab", "")

    /** Keys no build reads any more; the app deletes them at start. */
    val retiredKeys = listOf("app.lastSection", "app.lastDiscoverTab", "app.lastLibraryTab", "app.lastYtMusicTab")

    /** The codes of the caption tracks last picked anywhere (Now Playing, download pickers), most recent first. */
    val recentTranslateLanguages = StringSetSetting("captions.recentTranslateLanguages")

    /** The YT Music tab the app reopens on: a YtMusicTab key, blank = none yet. */
    val lastYtMusicTab = StringSetting("ytmusic.lastTab", "")

    /** The Library tab the app reopens on: a LibraryTab key, blank = none yet. */
    val lastLibraryTab = StringSetting("library.lastTab", "")

    /** The folder the Folders tab reopens on: its bucket id in decimal, blank = the root. */
    val libraryFoldersOpen = StringSetting("library.folders.open", "")

    /** A Library list's sort choice, `"<option index>,<1 = descending>"`; blank = the list's default. */
    fun librarySort(id: String) = StringSetting("library.sort.$id", "")

    /**
     * Fetch updates in the background as soon as they are found, so the update prompt opens ready
     * to install. On by default; the install itself always waits for the user's tap. Android and
     * desktop (iOS has no updater).
     */
    val autoDownloadUpdates = BoolSetting("update.autoDownload", true)

    /** The versionCode of the last launch (0 = none recorded), for the "updated" notice. */
    val lastRunVersionCode = IntSetting("update.lastRunVersionCode", 0)

    /**
     * The sha256 of the release whose automatic download failed. That release is never fetched
     * automatically again — the user downloads it from the update dialog — while a corrected one
     * (a new hash) is.
     */
    val updateAutoDownloadFailed = StringSetting("update.autoDownloadFailed", "")

    /** Anonymous stable device id — a random UUID minted on first launch by [anonymousDeviceId],
     *  never derived from hardware identity. Empty = unseeded. */
    val deviceId = StringSetting("telemetry.deviceId", "")

    /** The ymusic account's bearer token; empty = signed out. */
    val ymusicAccountToken = StringSetting("ymusicAccount.token", "")

    /** The account as the service last described it (JSON), shown until the next refresh answers. */
    val ymusicAccountCache = StringSetting("ymusicAccount.account", "")

    /** A random UUID per install for the account service's sign-up limits; never [deviceId], which stays account-free. */
    val ymusicAccountInstallId = StringSetting("ymusicAccount.installId", "")

    /**
     * Other devices signed in to the same ymusic account may control this one's playback (remote play). Read on a
     * TV or desktop, the devices that let themselves be controlled.
     */
    val remoteControlAllowed = BoolSetting("remotePlay.allowControl", true)

    /** The ymix service's last answer to whether ymix is on; false until it first answers. */
    val ymixEnabled = BoolSetting("ymix.enabled", false)

    /** The ymix service's last answer to whether it has stations; false until it first answers. */
    val ymixStations = BoolSetting("ymix.stations", false)

    /** The ymix room last picked (`global` or a country code); empty = global. */
    val ymixRoom = StringSetting("ymix.room", "")

    /** The one-time "a vote uses a ticket" hint was shown on this install. */
    val ymixVoteHintShown = BoolSetting("ymix.voteHintShown", false)

    /** "Claim Premium" for this device's Support Development app: `later` = put off, `claimed` = an account has it; empty = not asked yet. */
    val ymixSupporterClaim = StringSetting("ymix.supporterClaim", "")

    /** Purchase tokens of monthly coffees a plan change replaced, kept while Google Play still lists them. */
    val ymixReplacedCoffees = StringSetSetting("ymix.replacedCoffees")

    /** Plan changes not yet handed to the service, each `<new product id> <purchase token it replaces>`. */
    val ymixCoffeeChanges = StringSetSetting("ymix.coffeeChanges")

    /** The engine.js / player.js revision last loaded on this device (0 = never): reported before the bundle boots. */
    val lastLoadedEngineJsVer = IntSetting("telemetry.lastLoadedEngineJsVer", 0)
    val lastLoadedPlayerJsVer = IntSetting("telemetry.lastLoadedPlayerJsVer", 0)

    /** The versionCode a blocked native library was last reported for: one event per version, not per launch. */
    val nativeBlockReportedVersion = IntSetting("telemetry.nativeBlockReportedVersion", 0)

    /** The one-time offer to import from YMusic V3 was answered (Android); Settings keeps offering it. */
    val legacyImportAnswered = BoolSetting("legacyImport.answered", false)

    /**
     * Theme: "light" | "dark" | "amoled" (dark on pure black), or empty to follow the system appearance.
     *
     * Defaults to DARK rather than to the system: this is a music app that is mostly looked at
     * while something else has the foreground, and a white sheet is the wrong default for that.
     * Following the system is still one of the choices, just not the unset one.
     */
    val theme = StringSetting("app.theme", "dark")

    /**
     * Whether anonymous crash reports may be sent. Default OFF — reporting must never start before
     * the user said yes in Settings.
     */
    val crashReports = BoolSetting("telemetry.crashReports", true)

    /** When this install last uploaded a BotGuard dump, in epoch ms; empty = never. */
    val botguardDumpUploadedAt = StringSetting("telemetry.botguardDumpUploadedAt", "")

    /**
     * Whether anonymous usage stats (app opens and the like) may be sent. Default OFF, same
     * contract as [crashReports]: nothing is ever sent before the user said yes.
     */
    val stats = BoolSetting("telemetry.stats", true)

    /**
     * Enter picture-in-picture when the OS asks (Home / app switch) while Now Playing or
     * fullscreen video is up. Off: going to background drops to AudioOnly until the app returns.
     */
    val enablePip = BoolSetting("playback.enablePip", true)

    /**
     * Android: publish the audio session to equalizer apps (AudioEffect control-session broadcasts)
     * and bypass the in-app equalizer. Ignored on shells that don't offer it.
     */
    val systemAudioEffects = BoolSetting("playback.systemAudioEffects", true)

    /**
     * Android: when other audio pauses playback — [AUDIO_FOCUS_APPS] (default) follows audio focus
     * and pauses whenever another app plays, [AUDIO_FOCUS_CALLS] pauses only for phone calls.
     */
    val audioFocus = StringSetting("playback.audioFocus", AUDIO_FOCUS_APPS)
    const val AUDIO_FOCUS_CALLS = "calls"
    const val AUDIO_FOCUS_APPS = "apps"

    /** The sleep-timer dialog's last chosen duration, its starting value next time. */
    val sleepTimerMinutes = IntSetting("playback.sleepTimerMinutes", 30)

    /**
     * Where finished downloads are written — a media-store bucket uri (the folder is also a Library
     * bucket, since downloads land inside the local library). Empty = not chosen yet: the download
     * flow asks the user to pick a folder before the first download.
     */
    val downloadLocation = StringSetting("download.location", "")

    /**
     * Skip SponsorBlock segments on YouTube items. Default on; a per-video whitelist still
     * excludes individual videos.
     */
    val sponsorBlockEnabled = BoolSetting("playback.sponsorBlock", true)

    /**
     * YouTube's Stable volume: playback applies the loudness gain (streams, and files whose measured gain
     * was stored) and picks YouTube's dynamic-range-compressed track. Downloads and scans store the gain
     * either way. player.js reads this key over the settings protocol.
     */
    val stableVolume = BoolSetting("playback.stableVolume", true)

    /**
     * Overlay pictures-per-second on the Now Playing / fullscreen video hole.
     * Off by default. Sampling runs only while that hole is composed, the window is focused,
     * and playWhenReady is true.
     */
    val showFps = BoolSetting("debug.showFps", false)

    /** This install's id and ymusic sign-in: a copy restored or transferred onto another device must not hold them. */
    val deviceLocalKeys: Set<String> = setOf(ymusicAccountInstallId.key, ymusicAccountToken.key, ymusicAccountCache.key)
}
