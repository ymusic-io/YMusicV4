plugins {
    id("com.android.application")
    id("org.jetbrains.compose")
    id("org.jetbrains.kotlin.plugin.compose")
    id("io.sentry.android.gradle") version "6.18.0"
}

// Upload-only Sentry integration: the plugin injects the proguard UUID and ships release
// mapping.txt + the Kotlin sources to Sentry, so events symbolicate with source context.
// Runtime stays out of the plugin's hands — the SDK arrives via :telemetry
// (sentry-kotlin-multiplatform), not auto-install, and bytecode instrumentation has no
// consumer here (no performance tracing).
sentry {
    org.set("na-6d")
    projectName.set("ymusic-kmp")
    authToken.set(sentryAuthToken())
    includeProguardMapping.set(true)
    autoUploadProguardMapping.set(sentryAuthToken().isNotEmpty())
    autoInstallation { enabled.set(false) }
    tracingInstrumentation { enabled.set(false) }
    includeSourceContext.set(sentryAuthToken().isNotEmpty())
    // Reads the unstripped merged_native_libs; the APK's copies are stripped at packaging.
    uploadNativeSymbols.set(sentryAuthToken().isNotEmpty())
    includeNativeSources.set(sentryAuthToken().isNotEmpty())
    // The plugin only collects THIS module's sources; the app's frames live in the library
    // modules. Bundle every subproject source set that compiles into the Android app —
    // other targets' sets (jvmMain/desktop/apple) stay out, their actuals would collide.
    additionalSourceDirsForSourceContext.set(
        rootProject.subprojects
            .flatMap { p -> listOf("commonMain", "androidMain", "jvmCommonMain").map { p.file("src/$it/kotlin") } }
            .filter { it.isDirectory }
            .map { it.absolutePath }
            .toSet(),
    )
    telemetry.set(false)
}

val appVersionName = appVersionName()
val baseVersionCode = appVersionCode()
val versionCodeOffset = 10_000

// Outputs read YMusic-<versionName>-<abi>-release.apk.
base { archivesName.set("YMusic-$appVersionName") }

// The ABIs every native the app needs — quickjs, mse, ffmpeg — is built for. A device on any other
// ABI could install an APK carrying only some of them and crash at the first engine call.
val appAbis = FfmpegBuild.ANDROID_ABIS

android {
    namespace = "io.ymusic.android"
    compileSdk { version = release(Versions.compileSdk) { minorApiLevel = Versions.compileSdkMinor } }
    // AGP strips the packaged .so files with this NDK and silently packs them unstripped if it's missing;
    // keep in step with NDK_VERSION in .github/workflows/release.yml.
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "io.ymusic.android"
        minSdk = Versions.minSdk
        targetSdk = Versions.targetSdk
        versionCode = versionCodeOffset + baseVersionCode
        versionName = appVersionName
        // What the update manifests, the service's x-app-ver, telemetry and Settings › Versions compare, unlike
        // the installed versionCode.
        buildConfigField("int", "BASE_VERSION_CODE", "$baseVersionCode")
        buildConfigField("String", "SENTRY_DSN", "\"${sentryDsn()}\"")
        buildConfigField("String", "SENTRY_ENVIRONMENT", "\"${sentryEnvironment()}\"")
        buildConfigField("String", "GIT_COMMIT", "\"${gitCommit()}\"")
        // Base url of the remote config service. Empty = no request, compiled-in defaults.
        val configUrl = remoteConfigUrl()
        buildConfigField("String", "REMOTE_CONFIG_URL", "\"$configUrl\"")
        // The ymix server on this machine with -PuseLocalServerIp, in place of remote config's ymixUrl ("" otherwise).
        val devYmixUrl = localYmixServerUrl().orEmpty()
        buildConfigField("String", "DEV_YMIX_URL", "\"$devYmixUrl\"")
        // A dev server is plain http: cleartext is allowed only for a build whose service url is http.
        manifestPlaceholders["usesCleartextTraffic"] = (configUrl.startsWith("http://") || devYmixUrl.startsWith("http://")).toString()
        // The key remote engine/player bundles must be signed with. Empty = shipped bundles only.
        buildConfigField("String", "BUNDLE_PUBLIC_KEY", "\"${bundleSigningPublicKey()}\"")
        // The shipped engine_ymusic.js asset's revision (Versions.engineJsVersion).
        buildConfigField("long", "ENGINE_JS_VERSION", "${Versions.engineJsVersion}L")
    }

    // The libraries' own strings only in the languages the app has: English, and tl is the code they use for fil.
    androidResources {
        localeFilters += listOf("en", "tl")
        localeFilters += file("src/main/res").list().orEmpty()
            .mapNotNull { Regex("values-([a-z]{2,3}(?:-r[A-Z]{2})?)").matchEntire(it)?.groupValues?.get(1) }
    }

    buildFeatures {
        buildConfig = true
    }

    // One APK per ABI, no universal one. All share the versionCode: they are the same release.
    splits {
        abi {
            isEnable = true
            reset()
            include(*appAbis.toTypedArray())
        }
    }

    val releaseSigning = androidReleaseSigning()?.let { signing ->
        signingConfigs.create("release") {
            storeFile = signing.storeFile
            storePassword = signing.storePassword
            keyAlias = signing.keyAlias
            keyPassword = signing.keyPassword
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Without android.signing.* the release build is debug-signed: installable for
            // on-device testing, never distributable.
            signingConfig = releaseSigning ?: signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
        isCoreLibraryDesugaringEnabled = true
    }

    packaging {
        resources { excludes += "/META-INF/{AL2.0,LGPL2.1}" }
        // libffmpeg.so (CLI) + :mse's libav*.so sit together under lib/<abi>/. Legacy packaging
        // extracts them to nativeLibraryDir so the scanner can exec() the CLI (mmap'd libs can't)
        // and both the CLI and MSE load the same libav via $ORIGIN.
        jniLibs {
            useLegacyPackaging = true
        }
    }

    // Stage the prebuilt ffmpeg pack into a jniLibs source dir (build output, gitignored) so it packs
    // as per-ABI native libs. The metadata scanner execs libffmpeg.so from nativeLibraryDir; MSE
    // loads the same libav*.so. stageFfmpeg fills the dir; the merge task depends on it explicitly.
    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("ffmpegJniLibs").get().asFile)
}

val stageFfmpeg by tasks.registering(Copy::class) {
    dependsOn(rootProject.tasks.named("syncFfmpegAndroid"))
    into(layout.buildDirectory.dir("ffmpegJniLibs").get().asFile)
    appAbis.forEach { abi ->
        from(FfmpegBuild.androidPackDir(project, abi)) {
            into(abi)
            // Shared libav lives in the :mse AAR (same DSOs the CLI loads via $ORIGIN).
            exclude("libav*", "libsw*")
        }
    }
}
tasks.matching { it.name.startsWith("merge") && it.name.endsWith("JniLibFolders") }.configureEach {
    dependsOn(stageFfmpeg)
}

/** The Android product shell over :commonUi (see MainActivity). Plain Android app module —
 *  AGP 9's built-in Kotlin (com.android.application cannot combine with the KMP plugin). */
dependencies {
    coreLibraryDesugaring(Libs.desugarJdkLibs)
    implementation(project(":commonUi"))
    implementation(project(":media-scanner")) // pulls :media-store + :kmpFfmpeg (api) for the local Library
    implementation(Libs.AndroidX.coreKtx)
    implementation(Libs.AndroidX.activityCompose)
    implementation(Libs.Kotlinx.coroutinesAndroid)
    implementation(project(":kmpHttp:core"))
    implementation(project(":projectCommon"))
    implementation(project(":quickjs")) // QuickJsRuntime.hostVersions
    implementation(project(":remote-config"))
    implementation(project(":yt-media")) // the player-cache router (LocalMediaProxy) for the WebView
    implementation(Libs.Media3.session)
    implementation(project(":telemetry")) // api: sentry-kotlin-multiplatform + SentryLogger
    implementation(project(":log-store")) // the app log (logs.db)
    // androidx.media.app.NotificationCompat.MediaStyle for the playback notification.
    implementation("androidx.media:media:1.8.0")
    implementation(compose.material3)
    implementation(compose.foundation)
    implementation(compose.materialIconsExtended)
    implementation(compose.components.resources)
    implementation(Libs.AndroidX.biometric)
    implementation(Libs.AndroidX.palette) // widget colours from the cover
    implementation(Libs.AndroidX.carApp) // CarConnection: Android Auto is projecting
    implementation(Libs.AndroidX.fragment)
    implementation(Libs.AndroidX.cameraCore)
    implementation(Libs.AndroidX.cameraCamera2)
    implementation(Libs.AndroidX.cameraLifecycle)
    implementation(Libs.AndroidX.cameraView)
    implementation(Libs.Zxing.core)
}

// The engine bundle ships as an ASSET, not a compiled-in constant (its version is the
// generated ENGINE_JS_EMBED_VERSION const) — the
// JsSourceProvider reads it lazily and a cached remote update supersedes it at boot.
val engineJsBundle = configurations.create("engineJsBundle") {
    isCanBeConsumed = false
    isCanBeResolved = true
}
dependencies {
    "engineJsBundle"(project(":engine-js", "engineJs"))
}
val copyEngineJs by tasks.registering(Copy::class) {
    from(engineJsBundle) { rename { "engine_ymusic.js" } }
    into(layout.projectDirectory.dir("src/main/assets"))
}

tasks.matching { it.name.startsWith("merge") && it.name.endsWith("Assets") }.configureEach {
    dependsOn(copyEngineJs)
}

// Release builds also read src/main/assets from lintVital's model writer — same staged inputs.
tasks.matching { it.name.contains("lint", ignoreCase = true) }.configureEach {
    dependsOn(copyEngineJs)
}

// BuildConfig.VERSION_CODE is the installed code (versionCodeOffset + base); everything the app compares or reports
// must use BuildConfig.BASE_VERSION_CODE, the version every platform shares.
val checkVersionCodeReads by tasks.registering {
    // The source sets' code folders only: `src/main/assets` is another task's output.
    val sources = files(
        file("src").listFiles().orEmpty().flatMap { set -> listOf(set.resolve("kotlin"), set.resolve("java")) }.filter { it.isDirectory },
    ).asFileTree.matching { include("**/*.kt", "**/*.java") }
    inputs.files(sources)
    doLast {
        val installedCode = Regex("""\bBuildConfig\.VERSION_CODE\b""")
        val reads = sources.files.flatMap { file ->
            file.readLines().mapIndexedNotNull { index, line ->
                if (installedCode.containsMatchIn(line)) "${file.relativeTo(rootDir)}:${index + 1}" else null
            }
        }
        if (reads.isNotEmpty()) {
            throw GradleException(
                "BuildConfig.VERSION_CODE is Android's installed versionCode, not the app version; use " +
                    "BuildConfig.BASE_VERSION_CODE:\n" + reads.joinToString("\n"),
            )
        }
    }
}
tasks.matching { it.name == "preBuild" }.configureEach { dependsOn(checkVersionCodeReads) }
