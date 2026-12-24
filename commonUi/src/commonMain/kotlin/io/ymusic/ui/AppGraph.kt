package io.ymusic.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import io.ymusic.dynamicengine.DynamicEngineManager
import io.ymusic.dynamicengine.yt.handleWebViewPlayNext
import io.ymusic.imageloader.ImageLoader
import io.ymusic.mediastore.BetterMediaStore
import io.ymusic.player.LoopMode
import io.ymusic.player.PlayableItem
import io.ymusic.player.Player
import io.ymusic.player.VideoQualityState
import io.ymusic.remoteconfig.ApiService
import io.ymusic.remoteconfig.RemoteConfigData
import io.ymusic.remoteconfig.StatUsage
import io.ymusic.settings.AppSettings
import io.ymusic.settings.SettingsStore
import io.ymusic.settings.flow
import io.ymusic.settings.mapState
import io.ymusic.settings.put
import io.ymusic.ui.playhistory.PlayAgainRecorder
import io.ymusic.ui.playhistory.PlayHistoryStore
import io.ymusic.ui.sponsorblock.InMemorySponsorBlockStore
import io.ymusic.ui.sponsorblock.ServiceSponsorBlockApi
import io.ymusic.ui.sponsorblock.SponsorBlockApi
import io.ymusic.ui.sponsorblock.SponsorBlockCoordinator
import io.ymusic.ui.sponsorblock.SponsorBlockService
import io.ymusic.ui.sponsorblock.SponsorBlockStore
import kmpcommon.WorkerThread
import kmpcommon.log.Logger
import kotlinx.coroutines.CoroutineExceptionHandler
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.IO
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import projectcommon.error.DISK_FULL_CODE
import projectcommon.error.errorCode
import projectcommon.error.runSuspendCatching

/** The player-quality settings key — public because shell settings stores (iOS NSUserDefaults
 *  seeding) enumerate the keys they persist. */
const val PlaybackQualitySettingKey = "player.preferVideoQuality"
const val PlaybackAudioOnlyKey = "player.audioOnly"
const val PlaybackVolumeKey = "player.volume"
const val PlaybackSpeedKey = "player.speed"
const val PlaybackPitchKey = "player.pitch"
const val PlaybackEqKey = "player.eq"
const val PlaybackShuffleKey = "player.shuffle"
const val PlaybackLoopModeKey = "player.loopMode"

/** How a shell scan ended; the shared UI renders it as the user-facing summary. */
sealed interface ScanResult {
    data class Done(val scanned: Int, val added: Int, val updated: Int, val removed: Int, val failed: Int) : ScanResult

    /** A rescan of every library root found none to rescan. */
    data object NoFolders : ScanResult

    /** The metadata extractor (ffmpeg) is missing from this install. */
    data object ExtractorMissing : ScanResult
}

/**
 * A shell scan/rescan action: reports the running scanned-file count through [onProgress] while it
 * works, and returns how it ended (or null when a folder pick was canceled).
 */
typealias ScanAction = suspend (onProgress: (scanned: Int) -> Unit) -> ScanResult?

/**
 * Re-scan already-indexed folders. [folderUri] null means every library root; otherwise only that
 * folder and its children. Reports the running scanned-file count through [onProgress] and returns
 * how it ended.
 */
typealias RescanAction = suspend (folderUri: String?, onProgress: (scanned: Int) -> Unit) -> ScanResult?

/**
 * Everything the shared UI needs, built once by the platform shell (the composition root): the
 * running engine manager, the player facade, and the platform video surface. [playerSurface] hosts
 * the **one** shared video container the shell handed to the engines (a Swing panel on desktop, a
 * `FrameLayout` on Android) — each engine attaches its own surface (MSE / SurfaceView / ffmpeg)
 * into it and owns that surface's visibility, so the UI never needs to know which engine is active.
 *
 * [mediaStore] backs the Library screen; a shell without one (no local library yet) leaves it null.
 * [playHistory] is watch-time ranking (Library Recent play / Top tracks, Discover Top tracks) and the
 * "Play again" saved queues; null skips recording both.
 * [scanLibraryFolder] is the shell's directory-pick + scan action (desktop's FileDialog + media
 * scanner): it returns a user-facing summary line, or null when the pick was canceled.
 */
@OptIn(ExperimentalCoroutinesApi::class)
class AppGraph(
    val engines: DynamicEngineManager,
    /** This device's own player: [localPlayer]. */
    player: Player,
    val mediaStore: BetterMediaStore? = null,
    val playHistory: PlayHistoryStore? = null,
    /**
     * A throwaway guest launch: no sign-in, no account, no YouTube play history (Top tracks, Play
     * again) — nothing of it outlives the process. The local Library works as for anyone.
     */
    val guest: Boolean = false,
    val scanLibraryFolder: ScanAction? = null,
    /**
     * Opens the OS folder picker and registers the chosen folder as a Library bucket (a lightweight
     * `upsertBucket`, so it works even for an empty folder — no media scan), returning its bucket uri,
     * or null if the user canceled. Unlike [scanLibraryFolder] (which scans + reports a summary for the
     * Library pill), the caller needs the picked folder's identity — used to set a download location.
     * Null on shells without a folder picker.
     */
    val libraryFolderPicker: (suspend () -> String?)? = null,
    /** Whether the app can write into a folder [libraryFolderPicker] returned; Android checks the SAF grant,
     *  which some providers refuse (read-only). */
    val canWriteFolder: (String) -> Boolean = { true },
    /** Test-writes (creates, writes, deletes) a file in a would-be download folder; null when that works. */
    val probeDownloadFolder: suspend (String) -> FolderWriteProblem? = { null },
    /**
     * Re-scans already-added folders in place (no folder pick). [folderUri] null means every library
     * root; otherwise only that folder and its children. Null when the shell can't scan.
     */
    val rescanLibrary: RescanAction? = null,
    /**
     * Soft-deletes every Library folder whose storage grant the app no longer holds (Android SAF), so
     * its items stop showing as playable; re-adding the folder revives them. Null where grants can't be lost.
     */
    val pruneUngrantedFolders: (suspend () -> Unit)? = null,
    /**
     * Permanently deletes the item's FILE from storage (okio delete on desktop, SAF
     * DocumentsContract on Android) — the destructive half of the Library's "Remove from disk";
     * the UI removes the media-store row only after this returns. Throws on failure (surfaced in
     * the confirm dialog). Null hides the menu action entirely.
     */
    val deleteFromDisk: (suspend (io.ymusic.mediastore.model.MediaStoreItem) -> Unit)? = null,
    /** Reveal a file or folder (by its uri) in the OS file manager — desktop only; null on mobile,
     *  which hides every "Reveal in …" action. */
    val revealInFolder: (suspend (uri: String) -> Unit)? = null,
    /** That action's label in the host OS's own words ("Reveal in Finder" / "… in File Explorer"). */
    val revealInFolderLabel: io.ymusic.ui.strings.StringResource? = null,
    /** Opens the system share sheet with a text (a link). Null = the UI copies it to the clipboard instead. */
    val shareText: ((text: String) -> Unit)? = null,
    /** Renames downloaded files in place (Downloads' "Rename"); null hides the action. */
    val fileRenaming: FileRenaming? = null,
    /** Display version for the drawer header (e.g. "4.0.1 · arm64"); null hides the line. */
    val appVersion: String? = null,
    /** Settings › Versions: the build's versionName and versionCode; null hides the app line. */
    val appVersionName: String? = null,
    val appVersionCode: Int? = null,
    /** Settings › Versions: the engine.js / player.js revisions actually running. */
    val runningBundles: io.ymusic.remoteconfig.RunningBundles? = null,
    /** Thumbnail loading; null keeps the placeholder boxes (e.g. a shell without a cache dir yet). */
    val imageLoader: ImageLoader? = null,
    /** The app's root logger (Sentry-backed in the shells); screens fork their own scope off it. */
    val logger: kmpcommon.log.Logger? = null,
    /** The process's one settings store. */
    val settings: SettingsStore,
    /**
     * True when [playerSurface] may be shown at any size (MSE blit / ffmpeg frames scale) —
     * the mini player then hosts it as its 36dp art tile. False keeps a real-size docked preview
     * instead of shrinking the surface into the mini-player art.
     */
    val surfaceScalesDown: Boolean = false,
    /**
     * The platform browser WebView for the YouTube sign-in flow, provided by the shell (like
     * [playerSurface]) so the shared UI carries no WebView dependency. Null hosts fall through to
     * [cookieSignIn] (desktop QR / paste) or a "sign-in unavailable" note. It MUST use the
     * platform's default cookie store — the same jar the engine reads — so sign-in cookies reach the
     * login gate.
     */
    val loginBrowser: LoginBrowser? = null,
    /**
     * Desktop YouTube sign-in (QR / DevTools paste), provided by the shell like [loginBrowser].
     * Null on mobile.
     */
    val cookieSignIn: CookieSignIn? = null,
    /**
     * Reads the current YouTube/Google cookies from the shell's store. Null hides Settings ›
     * Accounts › Link devices together with [scanQrCode].
     */
    val exportSessionCookies: (suspend () -> List<SessionCookie>)? = null,
    /**
     * Opens the camera, scans one QR, and returns its raw payload (null if the user canceled).
     * Null hides Settings › Accounts › Link devices together with [exportSessionCookies].
     */
    val scanQrCode: (suspend () -> String?)? = null,
    /** Listens for one spoken query (see [SpeechEvent]); canceling the collection stops listening.
     *  Null hides the search field's mic. */
    val speechToText: (() -> kotlinx.coroutines.flow.Flow<SpeechEvent>)? = null,
    /**
     * OS PIN / biometric / passcode prompt. True if the user unlocked, false if they canceled.
     * Throws with message `no-lock` when the phone has no screen lock. Null hides Settings ›
     * Accounts › Link devices together with [exportSessionCookies] and [scanQrCode].
     */
    val confirmDeviceOwner: (suspend (title: String, subtitle: String) -> Boolean)? = null,
    /**
     * This device's name (the model on Android, the host name on desktop), shown by a phone asked to sign it in to
     * the ymusic account. Called off the main thread (it may block); null names it by its platform.
     */
    val deviceName: (() -> String?)? = null,
    /**
     * The offline-download queue service; null on a shell that can't download (headless test
     * graph) — the Downloads screen then shows an unavailable note. Built once per shell,
     * like [mediaStore].
     */
    val downloads: io.ymusic.download.DownloadService? = null,
    /**
     * Sends one anonymous report with the app logs (`FeedbackReports` in the shells) titled by [subject] — the
     * channel ("Github", "Email", "Copy") or the typed message — with the message typed in the Feedback
     * section, if any. Null drops the reports-off dialog and the message option from the Feedback section.
     */
    val captureFeedbackReport: (suspend (subject: String, message: String?) -> Unit)? = null,
    /** The OS and CPU for the Feedback section's info (e.g. "Android 16 · arm64-v8a"); null omits them. */
    val platformInfo: String? = null,
    /** The OS "save as" picker: a sink into the chosen file (the caller closes it), null when canceled.
     *  Null hides playlist backup. */
    val createDocument: (suspend (suggestedName: String, mimeType: String) -> okio.Sink?)? = null,
    /** The OS file picker: a source over the chosen file (the caller closes it), null when canceled.
     *  Null hides playlist restore. */
    val openDocument: (suspend (mimeTypes: List<String>) -> okio.Source?)? = null,
    /** Playlists other apps registered with the OS; null hides "Import from device". */
    val devicePlaylists: DevicePlaylistSource? = null,
    /** YMusic V3's data on this device (Android); null offers no import. */
    legacyImportSource: LegacyImportSource? = null,
    /**
     * The shell's self-updater; null where the platform store owns updates (iOS) or the shell
     * has none — the update prompt and its setting then never appear.
     */
    val updates: AppUpdates? = null,
    /** The YMusic service's latest config (flags, links); null without a service client. */
    val remoteConfig: SharedFlow<RemoteConfigData>? = null,
    /** The legacy Premium its buyers keep: on Android, the "Support Development" app is installed. */
    legacyPremium: StateFlow<Boolean> = MutableStateFlow(false),
    /**
     * Anonymous usage stats — `stats?.record("play")` from any screen. The consent gate and the
     * no-service case are its own business ([StatUsage.record] returns before doing any work);
     * null only in shells and tests that wire no recorder at all.
     */
    val stats: StatUsage? = null,
    /** The YMusic service (the QR sign-in relay rides it); null when this build has no service url. */
    val api: ApiService? = null,
    /** Builds the ymix service's clients at a base url ([ymix]); null leaves ymix off. */
    ymixClients: ((baseUrl: String) -> YmixClients)? = null,
    /**
     * A development ymix server (`-PuseLocalServerIp`): the service in place of [remoteConfig]'s `features.ymixUrl`,
     * and its own only leaf, never the config's production ones. Null in a release.
     */
    devYmixUrl: String? = null,
    /** Google Play Billing for the ymix store (the Android shell); null where the store says to buy on Android. */
    val storeBilling: StoreBilling? = null,
    /** The shell offers buying (Get more, Get tickets, Buy me a coffee); false (iOS, for now) shows no purchase entry. */
    val offersYmixShop: Boolean = true,
    /**
     * Desktop: true while the top-level window is being resized. The shell sets this from
     * `componentResized` and clears it after 300ms without another event. Unused on mobile.
     */
    val windowResizing: MutableStateFlow<Boolean> = MutableStateFlow(false),
    /** The shell honors [io.ymusic.settings.AppSettings.systemAudioEffects] (Android); false hides the setting. */
    val systemAudioEffects: Boolean = false,
    /** This device's system volume, for the devices that control it ([RemotePlay]); null where they can't set it. */
    val remoteDeviceVolume: io.ymusic.remoteplay.RemoteDeviceVolumeHost? = null,
    /** The shell honors [io.ymusic.settings.AppSettings.audioFocus] (Android); false hides the setting. */
    val audioFocusSetting: Boolean = false,
    /** The player cache, for its size limit and Settings' usage line; null hides the setting. */
    val playerCache: io.ymusic.ytmedia.cache.MediaCache? = null,
    /**
     * SponsorBlock skip-segment fetch, over [api]; null (no service) skips nothing. Shells pass a
     * SQLite [sponsorBlockStore] for cache + per-video whitelist.
     */
    sponsorBlockApi: SponsorBlockApi? = api?.let(::ServiceSponsorBlockApi),
    sponsorBlockStore: SponsorBlockStore = InMemorySponsorBlockStore(),
    // Kept last so shells pass it as the trailing lambda.
    val playerSurface: @Composable (modifier: Modifier) -> Unit,
) {
    /**
     * This device's own player, whatever [player] is routed to: what plays and sounds here, the saved playback
     * settings, live mode, and what another device controls.
     */
    val localPlayer: Player = player

    val sponsorBlock = SponsorBlockService(sponsorBlockApi, sponsorBlockStore, settings, logger)

    /** The Quick download preset, [QuickDownloadPreset.default] until one is saved. Change it with [saveQuickDownload]. */
    val quickDownload: StateFlow<QuickDownloadPreset> =
        settings.flow(AppSettings.quickDownloadPreset).mapState { QuickDownloadPreset.decode(it, downloads?.ffmpegAvailable == true) }

    suspend fun saveQuickDownload(preset: QuickDownloadPreset) = settings.put(AppSettings.quickDownloadPreset, preset.encode())
    /**
     * Bumped after a locale pick landed in the engine (SettingsScreen). The content locale itself
     * LIVES in the engine — the app only hears "it changed" and throws locale-shaped caches away.
     */
    val pip = PipCoordinator(localPlayer, settings)

    /** Uris readable only through a temporary grant ("Open with" a file), kept out of Play again, which outlives the grant. */
    val temporaryUris = MutableStateFlow<Set<String>>(emptySet())

    /** Per process, so the notice outlives an activity recreation. */
    internal val upgradeNotice by lazy { UpgradeNotice(settings, appVersionCode) }

    /** One per process — a second instance double-captures playback failures and double-credits watch time.
     *  Lazy: its collectors start at once and must only see a fully constructed graph. */
    val playback by lazy {
        val onFailure = CoroutineExceptionHandler { _, e -> logger?.fork("playback")?.captureError(e, "playback coordinator failed") }
        PlaybackCoordinator(this, CoroutineScope(SupervisorJob() + Dispatchers.Default + onFailure))
    }

    /** Work that must outlive any screen or activity: the process also runs without the UI. */
    internal val processScope = CoroutineScope(
        SupervisorJob() + Dispatchers.Main.immediate +
            CoroutineExceptionHandler { _, e -> logger?.fork("app")?.captureError(e, "process-scope job failed") },
    )

    private val mutableYmix = MutableStateFlow<YmixServices?>(null)

    /**
     * ymix (the ymusic account, the watched room, the store) at the service url remote config names, `features.ymixUrl`
     * (or [devYmixUrl]): from the cached config at start, rebuilt whenever the url changes, null while there is none.
     */
    val ymix: StateFlow<YmixServices?> = mutableYmix.asStateFlow()

    /**
     * Remote play among the ymusic account's devices: this device controlling another ([RemotePlay.devices]) and,
     * on a TV or desktop, being controlled. Null while [ymix] is.
     */
    val remotePlay: StateFlow<RemotePlay?> = ymix.map { it?.remotePlay }.stateIn(processScope, SharingStarted.Eagerly, null)

    /**
     * [ymix]'s live mode follows a room or a station: its rules hold (speed, order, the room's queue). The device the
     * app plays on counts ([YmixServices.live]).
     */
    val ymixFollowing: StateFlow<Boolean> = ymix.flatMapLatest { it?.live?.following ?: flowOf(false) }
        .stateIn(processScope, SharingStarted.Eagerly, false)

    /** This device's own player follows a room or a station ([YmixServices.localLive]). */
    private val ownFollowing: StateFlow<Boolean> = ymix.flatMapLatest { it?.localLive?.following ?: flowOf(false) }
        .stateIn(processScope, SharingStarted.Eagerly, false)

    /**
     * The video this device's own live mode trims as the room's play; null on any other track, which SponsorBlock arms
     * itself.
     */
    val ymixPlayVideoId: StateFlow<String?> = ymix.flatMapLatest { it?.localLive?.livePlay ?: flowOf(null) }
        .map { it?.videoId }
        .stateIn(processScope, SharingStarted.Eagerly, null)

    /** [ymix]'s live mode follows a voting room: no seek or skip. */
    val ymixLocked: StateFlow<Boolean> = ymix.flatMapLatest { it?.live?.locked ?: flowOf(false) }
        .stateIn(processScope, SharingStarted.Eagerly, false)

    private val ownLocked: StateFlow<Boolean> = ymix.flatMapLatest { it?.localLive?.locked ?: flowOf(false) }
        .stateIn(processScope, SharingStarted.Eagerly, false)

    /** "Play on TV": whether the app's controls drive this device or another of the ymusic account. */
    val remotePlayMode = RemotePlayMode(ymix, localPlayer, processScope, logger)

    /**
     * The player every screen and control drives: [localPlayer], or the device played on while [remotePlayMode] is
     * on. The one place the two are switched.
     */
    val player: Player = RoutedPlayer(localPlayer, remotePlayMode.player)

    /** Every control's seeks, skips and queue jumps. */
    val transport = PlayerTransport(this.player) { ymix.value?.live }

    /** Premium, the drawer's badge: the signed-in ymusic account's [io.ymusic.ymix.YmixMe.premium], or the legacy one. */
    val premium: StateFlow<Boolean> = combine(legacyPremium, ymix.flatMapLatest { it?.room?.me ?: flowOf(null) }) { legacy, me ->
        legacy || me?.premium == true
    }.stateIn(processScope, SharingStarted.Eagerly, legacyPremium.value)

    /** Sign-in state, one per process; probes the login on first use. */
    internal val account by lazy { AccountController(this, processScope) }

    /** Library scans, one per process so a scan outlives the screen and the activity that started it. */
    internal val scans by lazy { ScanController(processScope, logger?.fork("library-scan")) }

    /** The import from YMusic V3; null where there is none. A guest launch keeps nothing, so it imports nothing. */
    internal val legacyImport: LegacyImportController? by lazy { legacyImportSource?.takeUnless { guest }?.let { LegacyImportController(this, it) } }

    /**
     * Applies a folder pick whose caller is gone: Android killed the process (or the screen) while the picker
     * covered it, then delivered the picked [uri] to a fresh one. [asDownloadLocation] makes it the download
     * location (the shell has registered its bucket already); either way the folder is then scanned.
     */
    fun adoptPickedFolder(uri: String, asDownloadLocation: Boolean) {
        processScope.launch {
            if (asDownloadLocation && !assignDownloadFolder(this@AppGraph, uri, scans::notify)) return@launch
            val rescan = rescanLibrary ?: return@launch
            scans.start { onProgress -> rescan(uri, onProgress) }
        }
    }

    private val appliedUiLanguage = MutableStateFlow(uiLanguageTag(settings).also(::applyUiLocale))

    /** The UI language in effect; the composition rebuilds on it (the platform locale is not snapshot state). */
    val uiLanguage: StateFlow<String> = appliedUiLanguage

    /** Puts [uiLanguage] back as the platform locale after the system reset it (an Android system language change). */
    fun reapplyUiLanguage() = applyUiLocale(appliedUiLanguage.value)

    init {
        // Settings reach the player, cache and locale here, not in App: the process also runs without the UI
        // (Android Auto, media buttons, the playback service).
        val bindings = processScope
        bindings.launch {
            settings.flow(AppSettings.uiLanguage).map { uiLanguageTag(settings) }.distinctUntilChanged().collect { tag ->
                applyUiLocale(tag)
                appliedUiLanguage.value = tag
            }
        }
        bindings.launch { AppSettings.retiredKeys.forEach { settings.remove(it) } }
        bindYmix(bindings, ymixClients, devYmixUrl)
        bindPlayerConfig(bindings)
        // A room plays as published and only the room queues; the saved speed, pitch, repeat and shuffle stay
        // the user's own.
        bindings.launch {
            ownFollowing.collect {
                localPlayer.setRateLocked(it)
                localPlayer.setQueueLocked(it)
            }
        }
        // A station's playlist loops; a voting room's queue plays once through.
        bindings.launch {
            combine(ownFollowing, ownLocked) { following, room -> if (!following) null else if (room) LoopMode.None else LoopMode.All }
                .collect(localPlayer::setOrderLock)
        }
        bindings.launch { pip.pictureHidden.collect { localPlayer.setVideoHidden(it) } }
        bindings.launch { settings.flow(AppSettings.stableVolume).collect { localPlayer.setStableVolume(it) } }
        bindPlayerCacheLimit(bindings)
        SponsorBlockCoordinator(this, bindings)
        bindings.launch {
            localPlayer.watchNextSeen.collect { seen ->
                // The Recommended feed's raw material; a failed hand-off must never disturb playback.
                runSuspendCatching { engines.handleWebViewPlayNext(seen.videoId, seen.contentsJson) }
                    .onFailure { logger?.fork("watch-next-harvest")?.log(Logger.Level.WARN, "harvest hand-off failed", it) }
            }
        }
        // Process-lifetime like the graph itself: every queue is recorded, whatever screen is up.
        playHistory?.takeUnless { guest }?.let {
            PlayAgainRecorder(localPlayer, it.playAgain, logger?.fork("play-again")) { item ->
                item is PlayableItem.LocalMedia && item.uri in temporaryUris.value
            }
                .start(CoroutineScope(SupervisorJob() + Dispatchers.Default))
        }
        bindings.launch {
            val savedLoop = settings.string(PlaybackLoopModeKey, "").value
            localPlayer.setLoopMode(LoopMode.entries.firstOrNull { it.name == savedLoop } ?: LoopMode.None)
            localPlayer.setShuffle(settings.string(PlaybackShuffleKey, "0").value == "1")
            localPlayer.queue.map { it.shuffle to it.loopMode }.distinctUntilChanged().collect { (shuffle, loop) ->
                settings.putString(PlaybackShuffleKey, if (shuffle) "1" else "0")
                settings.putString(PlaybackLoopModeKey, loop.name)
            }
        }
    }

    /**
     * Brings Now Playing to the front, over whatever page is up, for a song that was just put up: straight in full
     * screen on a TV, as TV apps do. Main thread.
     */
    internal fun showNowPlaying() {
        if (platformIsTelevision) {
            nowPlayingQueueShown.value = false
            pip.fullscreenRequested.value = true
        }
        pip.nowPlayingOpen.value = true
    }

    /** Builds [ymix] at every url [devYmixUrl] or remote config names, closing the one it replaces. */
    private fun bindYmix(scope: CoroutineScope, clients: ((baseUrl: String) -> YmixClients)?, devYmixUrl: String?) {
        if (clients == null) return
        val config = remoteConfig
        val urls: Flow<String?>
        val leaves: StateFlow<List<String>>
        if (devYmixUrl != null) {
            urls = flowOf(devYmixUrl)
            leaves = MutableStateFlow(listOf(devYmixUrl))
        } else {
            if (config == null) return
            urls = config.map { it.features.ymixUrl }
            leaves = config.map { it.features.ymixLeaves }.distinctUntilChanged()
                .stateIn(scope, SharingStarted.Eagerly, config.replayCache.lastOrNull()?.features?.ymixLeaves.orEmpty())
        }
        scope.launch {
            urls.distinctUntilChanged().collect { url ->
                mutableYmix.value?.close()
                mutableYmix.value = url?.let {
                    YmixServices(it, clients(it), leaves, localPlayer, settings, storeBilling, processScope, logger, remotePlayMode::liveAllowed, remotePlayMode.player, remotePlayMode.playingOn, ::showNowPlaying, remoteDeviceVolume) { token, queued ->
                        NextQueueSource.resume(token, engines, queued, logger?.fork("queue-source"))
                    }
                }
            }
        }
    }

    /** Restores the saved quality, audio-only, volume, speed, pitch and EQ, and saves every later change. */
    private fun bindPlayerConfig(scope: CoroutineScope) {
        scope.launch {
            val quality = settings.string(PlaybackQualitySettingKey, VideoQualityState.AUTO).value
            if (quality != VideoQualityState.AUDIO_ONLY) localPlayer.selectVideoQuality(quality)
            localPlayer.setAudioOnly(settings.string(PlaybackAudioOnlyKey, "1").value != "0")
            localPlayer.volume = settings.string(PlaybackVolumeKey, "1").value.toFloatOrNull()?.coerceIn(0f, 1f) ?: 1f
            localPlayer.speed = settings.string(PlaybackSpeedKey, "1").value.toFloatOrNull()?.coerceIn(0.25f, 4f) ?: 1f
            localPlayer.setPitch(settings.string(PlaybackPitchKey, "1").value.toFloatOrNull()?.coerceIn(0.5f, 2f) ?: 1f)
            settings.string(PlaybackEqKey, "").value.split(',').mapNotNull { it.toFloatOrNull() }.let { eq ->
                if (eq.size >= 12) {
                    localPlayer.setBassBoost(eq[0])
                    localPlayer.setVirtualizer(eq[1])
                    localPlayer.setEqBands(eq.drop(2).take(10))
                    eq.getOrNull(12)?.let { localPlayer.setPreamp(it) }
                }
            }
            launch {
                localPlayer.config.map { it.preferVideoQuality.first }.distinctUntilChanged()
                    .collect { settings.putString(PlaybackQualitySettingKey, it) }
            }
            launch {
                combine(localPlayer.config.map { it.audioOnly }, pip.demotedToAudioOnly) { audioOnly, demoted ->
                    audioOnly.takeUnless { demoted }
                }.filterNotNull().distinctUntilChanged()
                    .collect { settings.putString(PlaybackAudioOnlyKey, if (it) "1" else "0") }
            }
            launch {
                localPlayer.config.map { listOf(it.volume, it.speed, it.pitchFactor) to Triple(it.bassBoostDb, it.virtualizer, it.eqBands to it.preampDb) }
                    .distinctUntilChanged()
                    .collect { (levels, eq) ->
                        settings.putString(PlaybackVolumeKey, levels[0].toString())
                        settings.putString(PlaybackSpeedKey, levels[1].toString())
                        settings.putString(PlaybackPitchKey, levels[2].toString())
                        // bass, virtualizer, 10 bands, preamp — preamp last so 12-value saves still load.
                        settings.putString(PlaybackEqKey, "${eq.first},${eq.second},${eq.third.first.joinToString(",")},${eq.third.second}")
                    }
            }
        }
    }

    private fun bindPlayerCacheLimit(scope: CoroutineScope) {
        val cache = playerCache ?: return
        scope.launch {
            settings.flow(AppSettings.playerCacheMaxMb).collect { mb ->
                runSuspendCatching { withContext(Dispatchers.IO) { cache.blobs.setMaxSize(mb * 1024L * 1024L) } }
                    .onFailure { error ->
                        val log = logger?.fork("player-cache")
                        if (error.errorCode() == DISK_FULL_CODE) {
                            log?.log(Logger.Level.WARN, "player cache cap: storage is full", error)
                        } else {
                            log?.captureError(error, "player cache cap failed")
                        }
                    }
            }
        }
    }

    /** Video-only Now Playing: stretch the picture to the hole. The other layouts always fit. */
    val videoFillScreen = mutableStateOf(false)

    /** Landscape Now Playing shows the queue beside the video, in full screen too; kept while the app runs. */
    val nowPlayingQueueShown = mutableStateOf(true)

    /** Fullscreen only: how the video follows the phone's rotation, regardless of the system lock. */
    val videoRotation = mutableStateOf(VideoRotation.Free)

    val localeEpoch = MutableStateFlow(0)

    /** App-wide reload signal (desktop F5/Cmd+R): the visible feed surface refetches. */
    val refreshRequests = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    fun requestRefresh() {
        refreshRequests.tryEmit(Unit)
    }

    /** The app's window is back on screen. Main thread. */
    fun onReturnedToForeground() {
        ymix.value?.purchases?.recheck()
    }
}

/** Renaming a media file in its own folder. */
@WorkerThread
interface FileRenaming {
    /** The file's current name, extension included; null when it is gone. */
    fun nameOf(uri: String): String?

    /** Renames the file to [newName] (extension included) and returns its new uri. Throws on failure. */
    fun rename(uri: String, newName: String): String
}
