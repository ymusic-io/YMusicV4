package io.ymusic.dynamicengine

import kmpcommon.log.Logger
import kmphttp.KmpHttpClient
import kmphttp.RequestBuilder
import kmphttp.asyncSource
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okio.Buffer
import okio.ByteString
import okio.ByteString.Companion.encodeUtf8
import okio.FileSystem
import okio.Path

/** The oldest remote config a bundle accepts: every use of one refreshes a config older than this. */
const val BUNDLE_CONFIG_MAX_AGE_MS: Long = 10 * 60 * 1000L

private const val MAX_REJECTED_BUNDLES = 20

/**
 * Where an updatable JS bundle (engine.js, player.js) comes from: the build's EMBEDDED copy is
 * the floor everything degrades to, a CACHED remote copy (persisted by [store]) rides above it,
 * and remote config names newer versions ([published]). A remote copy is only ever used once its
 * signature checks out ([verifyBundleSignature]) — on download AND on every cached load.
 */
interface JsSourceProvider {
    /** The cached remote bundle `(source, version)` — local reads only, never fetches. Null when
     *  nothing is cached, the cache is unreadable or fails its signature (it is then deleted), or
     *  the cached version is older than the embedded copy (an app update supersedes a stale push). */
    suspend fun getCached(): Pair<String, Long>?

    /** The build's embedded bundle `(source, version)` — always available, the fallback. */
    suspend fun getEmbed(): Pair<String, Long>

    /** The bundle is in use: refresh the remote config in the background when it is older than
     *  [BUNDLE_CONFIG_MAX_AGE_MS]. Returns at once; a refreshed config arrives through [published]. */
    fun checkUpdate()

    /** The published bundle, the held config's first, then every config the app receives. */
    val published: Flow<SignedBundleRef?>

    /** Download [remote] and verify its signature (a mismatch throws [BundleSignatureException]).
     *  Nothing is kept: the caller [stage]s it, boots it, and [store]s it only once it booted. */
    suspend fun download(remote: SignedBundleRef): VerifiedBundle

    /** Cache [bundle] for [getCached]; a staged copy of it or of an older version is dropped. */
    suspend fun store(bundle: VerifiedBundle)

    /** The [stage]d bundle — local reads only — when it verifies, is newer than the cache and the
     *  embed, and was never [reject]ed; null otherwise (a stale or broken one is dropped). */
    suspend fun getStaged(): VerifiedBundle? = null

    /** Keep [bundle] for [getStaged] until it boots ([store]) or will not ([reject]): the next
     *  session boots it, in this launch or a later one. */
    suspend fun stage(bundle: VerifiedBundle) = Unit

    /** Whether [remote] once failed to boot here ([reject]): it is not downloaded again. */
    suspend fun isRejected(remote: SignedBundleRef): Boolean = false

    /** [bundle] failed to boot: it leaves staging and is never staged or booted here again. */
    suspend fun reject(bundle: VerifiedBundle) = Unit
}

/** A downloaded remote bundle whose signature checked out. */
class VerifiedBundle internal constructor(
    val remote: SignedBundleRef,
    val source: String,
    internal val bytes: ByteString,
) {
    val version: Long get() = remote.version
}

/** A published remote bundle, as remote config names it. [signature]: see [verifyBundleSignature]. */
data class SignedBundleRef(val version: Long, val url: String, val signature: String)

/** The remote-config seam. */
interface JsConfigProvider {
    /** The bundle the held config names (null: none) first, then each config's fetched since. */
    val published: Flow<SignedBundleRef?>

    /** Fetch in the background when the config is older than [acceptMaxAgeMs]; reports nothing. */
    fun checkUpdate(acceptMaxAgeMs: Long)
}

/** A remote bundle whose bytes do not match its signature under the pinned key. */
class BundleSignatureException(message: String) : Exception(message)

/**
 * The BUILD-EMBEDDED engine bundle as a source — for desktop probes and test rigs. The Android/desktop
 * apps load the same bundle from app assets instead ([DefaultJsSourceProvider]), never call this, and
 * R8 strips the embedded constant with it.
 */
fun embeddedEngineJsSource(): JsSourceProvider =
    StaticJsSource(io.ymusic.dynamicengine.internal.ENGINE_JS, io.ymusic.dynamicengine.internal.ENGINE_JS_VERSION)

/** Embedded MSE player bundle (`player.js`) — [DynamicEnginePlayer] default. */
fun embeddedPlayerJsSource(): JsSourceProvider =
    StaticJsSource(io.ymusic.dynamicengine.internal.PLAYER_JS, io.ymusic.dynamicengine.internal.PLAYER_JS_VERSION)

/** The embedded bundles' revisions — what a device runs until a remote copy is loaded. */
const val EMBEDDED_ENGINE_JS_VERSION: Long = io.ymusic.dynamicengine.internal.ENGINE_JS_VERSION
const val EMBEDDED_PLAYER_JS_VERSION: Long = io.ymusic.dynamicengine.internal.PLAYER_JS_VERSION

/** The updatable engine bundle over the compiled-in `engine.js` — for a shell without app assets (iOS). */
fun engineJsSource(
    client: KmpHttpClient,
    config: JsConfigProvider,
    publicKey: String,
    fileSystem: FileSystem,
    directory: Path,
    now: () -> Long,
    logger: Logger? = null,
    ioDispatcher: CoroutineDispatcher = Dispatchers.Default,
): JsSourceProvider = DefaultJsSourceProvider(
    client = client,
    config = config,
    name = ENGINE_BUNDLE,
    publicKey = publicKey,
    embedVersion = io.ymusic.dynamicengine.internal.ENGINE_JS_VERSION,
    embedSource = { io.ymusic.dynamicengine.internal.ENGINE_JS },
    fileSystem = fileSystem,
    directory = directory,
    now = now,
    logger = logger,
    ioDispatcher = ioDispatcher,
)

/** The updatable MSE player bundle: the compiled-in `player.js` under a signed remote copy. */
fun playerJsSource(
    client: KmpHttpClient,
    config: JsConfigProvider,
    publicKey: String,
    fileSystem: FileSystem,
    directory: Path,
    now: () -> Long,
    logger: Logger? = null,
    ioDispatcher: CoroutineDispatcher = Dispatchers.Default,
): JsSourceProvider = DefaultJsSourceProvider(
    client = client,
    config = config,
    name = PLAYER_BUNDLE,
    publicKey = publicKey,
    embedVersion = io.ymusic.dynamicengine.internal.PLAYER_JS_VERSION,
    embedSource = { io.ymusic.dynamicengine.internal.PLAYER_JS },
    fileSystem = fileSystem,
    directory = directory,
    now = now,
    logger = logger,
    ioDispatcher = ioDispatcher,
)

/** The signed [verifyBundleSignature] names of the two remote bundles. */
const val ENGINE_BUNDLE = "engine"
const val PLAYER_BUNDLE = "player"

/** An embed-only [JsSourceProvider] — no cache, no remote. Tests and fixed-bundle callers. */
class StaticJsSource(private val source: String, private val version: Long = 0L) : JsSourceProvider {
    override suspend fun getCached(): Pair<String, Long>? = null
    override suspend fun getEmbed(): Pair<String, Long> = source to version
    override fun checkUpdate() = Unit
    override val published: Flow<SignedBundleRef?> = emptyFlow()
    override suspend fun download(remote: SignedBundleRef): VerifiedBundle = error("a static bundle has no remote")
    override suspend fun store(bundle: VerifiedBundle) = error("a static bundle has no remote")
}

/**
 * The file-backed [JsSourceProvider]: the cached bundle and its metadata live under [directory]
 * (`bundle.js` + `bundle.meta`), a downloaded one that has not booted yet beside it (`staged.js` +
 * `staged.meta`, whose fourth line is the url), and one line per bundle that would not boot in
 * `rejected` (`<version> <sha256 hex> <signature>`). The embedded copy loads lazily through
 * [embedSource]. A torn, corrupt or tampered file reads as absent, never an error: the embed is
 * always there. The Rust app keeps the same files in the same format.
 *
 * The disk is not trusted — any process of this user can rewrite those files — so a cached or
 * staged bundle is re-hashed and its stored signature re-checked on every read.
 */
class DefaultJsSourceProvider(
    private val client: KmpHttpClient,
    private val config: JsConfigProvider,
    /** The bundle's signed name ([ENGINE_BUNDLE] / [PLAYER_BUNDLE]). */
    private val name: String,
    /** The pinned signing key, base64 SPKI. Blank: no remote bundle is ever trusted. */
    private val publicKey: String,
    private val embedVersion: Long,
    private val embedSource: suspend () -> String,
    private val fileSystem: FileSystem,
    private val directory: Path,
    private val now: () -> Long,
    private val logger: Logger? = null,
    /** Blocking file IO runs here — `Dispatchers.IO` on the JVM shells; not a common API
     *  (internal on native), so the default matches DiskCacheStore's. */
    private val ioDispatcher: CoroutineDispatcher = Dispatchers.Default,
) : JsSourceProvider {

    private val log = logger?.fork("js-source")
    private val lock = Mutex()
    private var embed: Pair<String, Long>? = null

    private val bundleFile get() = directory / "bundle.js"
    private val metaFile get() = directory / "bundle.meta"
    private val stagedFile get() = directory / "staged.js"
    private val stagedMetaFile get() = directory / "staged.meta"
    private val rejectedFile get() = directory / "rejected"

    private class Meta(val version: Long, val storedAt: Long, val signature: String, val url: String = "")

    private class Rejection(val version: Long, val sha256: String, val signature: String)

    private fun readMeta(file: Path = metaFile): Meta? = try {
        if (!fileSystem.exists(file)) {
            null
        } else {
            val lines = fileSystem.read(file) { readUtf8() }.lines()
            val version = lines.getOrNull(0)?.toLongOrNull()
            val storedAt = lines.getOrNull(1)?.toLongOrNull()
            if (version == null || storedAt == null) {
                null
            } else {
                Meta(version, storedAt, lines.getOrNull(2).orEmpty(), lines.getOrNull(3).orEmpty())
            }
        }
    } catch (error: okio.IOException) {
        log?.log(Logger.Level.WARN, "bundle meta ${file.name} unreadable — treating as absent", error)
        null
    }

    private fun writeMeta(meta: Meta) {
        fileSystem.createDirectories(directory)
        fileSystem.write(metaFile) { writeUtf8("${meta.version}\n${meta.storedAt}\n${meta.signature}\n") }
    }

    private fun writeAtomically(file: Path, bytes: ByteString) {
        fileSystem.createDirectories(directory)
        val partial = directory / "${file.name}.tmp"
        fileSystem.write(partial) { write(bytes) }
        fileSystem.atomicMove(partial, file)
    }

    private fun readBytes(file: Path): Buffer? = try {
        if (!fileSystem.exists(file)) null else fileSystem.read(file) { Buffer().also { readAll(it) } }
    } catch (error: okio.IOException) {
        log?.log(Logger.Level.WARN, "bundle ${file.name} unreadable — treating as absent", error)
        null
    }

    private fun readRejected(): List<Rejection> = try {
        if (!fileSystem.exists(rejectedFile)) {
            emptyList()
        } else {
            fileSystem.read(rejectedFile) { readUtf8() }.lines().mapNotNull { line ->
                val parts = line.split(' ')
                val version = parts.getOrNull(0)?.toLongOrNull()
                if (version == null || parts.size < 3) null else Rejection(version, parts[1], parts[2])
            }
        }
    } catch (error: okio.IOException) {
        log?.log(Logger.Level.WARN, "rejected $name bundles unreadable — treating as none", error)
        emptyList()
    }

    private fun dropStaged() {
        fileSystem.delete(stagedFile, mustExist = false)
        fileSystem.delete(stagedMetaFile, mustExist = false)
    }

    private fun authentic(version: Long, bytes: Buffer, signature: String): Boolean =
        publicKey.isNotBlank() && verifyBundleSignature(publicKey, name, version, bytes.sha256().hex(), signature)

    override suspend fun getCached(): Pair<String, Long>? = lock.withLock {
        withContext(ioDispatcher) {
            val meta = readMeta() ?: return@withContext null
            // An app update's embedded bundle supersedes an OLDER cached remote push.
            if (meta.version < embedVersion) return@withContext null
            val bytes = try {
                if (!fileSystem.exists(bundleFile)) return@withContext null
                fileSystem.read(bundleFile) { Buffer().also { readAll(it) } }
            } catch (e: okio.IOException) {
                log?.log(Logger.Level.WARN, "cached bundle unreadable — falling back to embed", e)
                return@withContext null
            }
            if (!authentic(meta.version, bytes, meta.signature)) {
                log?.log(Logger.Level.WARN, "cached $name bundle v${meta.version} fails its signature — deleted")
                fileSystem.delete(bundleFile, mustExist = false)
                writeMeta(Meta(-1L, meta.storedAt, ""))
                return@withContext null
            }
            bytes.readUtf8() to meta.version
        }
    }

    override suspend fun getEmbed(): Pair<String, Long> = lock.withLock {
        embed ?: (embedSource() to embedVersion).also { embed = it }
    }

    override fun checkUpdate() {
        config.checkUpdate(BUNDLE_CONFIG_MAX_AGE_MS)
    }

    /** Blank key: no remote bundle is ever trusted, so none is ever published. */
    override val published: Flow<SignedBundleRef?> =
        config.published.map { it.takeIf { publicKey.isNotBlank() } }

    override suspend fun download(remote: SignedBundleRef): VerifiedBundle {
        val bytes = downloadBytes(remote.url)
        if (!authentic(remote.version, bytes, remote.signature)) {
            throw BundleSignatureException("$name bundle v${remote.version} from ${remote.url} fails its signature")
        }
        val snapshot = bytes.readByteString()
        return VerifiedBundle(remote, snapshot.utf8(), snapshot)
    }

    override suspend fun store(bundle: VerifiedBundle) {
        lock.withLock {
            withContext(ioDispatcher) {
                fileSystem.createDirectories(directory)
                fileSystem.write(bundleFile) { write(bundle.bytes) }
                writeMeta(Meta(bundle.version, now(), bundle.remote.signature))
                val staged = readMeta(stagedMetaFile)
                if (staged != null && staged.version <= bundle.version) dropStaged()
            }
        }
    }

    override suspend fun getStaged(): VerifiedBundle? = lock.withLock {
        withContext(ioDispatcher) {
            val meta = readMeta(stagedMetaFile)
            val floor = maxOf(embedVersion, readMeta()?.version ?: Long.MIN_VALUE)
            val bytes = if (meta != null && meta.version > floor) readBytes(stagedFile) else null
            val bundle = when {
                meta == null || bytes == null -> null
                !authentic(meta.version, bytes, meta.signature) -> {
                    log?.log(Logger.Level.WARN, "staged $name bundle v${meta.version} fails its signature — dropped")
                    null
                }
                else -> {
                    val snapshot = bytes.readByteString()
                    val sha256 = snapshot.sha256().hex()
                    if (readRejected().any { it.version == meta.version && it.sha256 == sha256 }) {
                        null
                    } else {
                        VerifiedBundle(SignedBundleRef(meta.version, meta.url, meta.signature), snapshot.utf8(), snapshot)
                    }
                }
            }
            if (bundle == null) dropStaged()
            bundle
        }
    }

    override suspend fun stage(bundle: VerifiedBundle) {
        lock.withLock {
            withContext(ioDispatcher) {
                writeAtomically(stagedFile, bundle.bytes)
                val meta = "${bundle.version}\n${now()}\n${bundle.remote.signature}\n${bundle.remote.url}\n"
                writeAtomically(stagedMetaFile, meta.encodeUtf8())
            }
        }
    }

    override suspend fun isRejected(remote: SignedBundleRef): Boolean = lock.withLock {
        withContext(ioDispatcher) {
            readRejected().any { it.version == remote.version && it.signature == remote.signature }
        }
    }

    override suspend fun reject(bundle: VerifiedBundle) {
        lock.withLock {
            withContext(ioDispatcher) {
                val entry = Rejection(bundle.version, bundle.bytes.sha256().hex(), bundle.remote.signature)
                val kept = (readRejected() + entry).takeLast(MAX_REJECTED_BUNDLES)
                val text = kept.joinToString("") { "${it.version} ${it.sha256} ${it.signature}\n" }
                writeAtomically(rejectedFile, text.encodeUtf8())
                if (readMeta(stagedMetaFile)?.version == bundle.version) dropStaged()
            }
        }
    }

    private suspend fun downloadBytes(url: String): Buffer {
        val response = client.execute(
            RequestBuilder().url(url).build(),
            client.defaultRedirectOptions,
            null,
        )
        try {
            check(response.code == 200) { "bundle download answered HTTP ${response.code}" }
            val src = response.body.asyncSource()
            val buffer = Buffer()
            val tmp = Buffer()
            while (true) {
                val read = src.read(tmp, 64 * 1024L)
                if (read == -1L) break
                buffer.write(tmp, read)
            }
            return buffer
        } finally {
            try {
                response.close()
            } catch (_: Throwable) {
            }
        }
    }
}
