@file:Suppress("UnstableApiUsage")

import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    kotlin("multiplatform")
    id("com.android.kotlin.multiplatform.library")
}

kotlin {
    jvm {
        compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
    }

    android {
        namespace = "io.ymusic.remoteplay"
        compileSdk { version = release(Versions.compileSdk) { minorApiLevel = Versions.compileSdkMinor } }
        minSdk = Versions.minSdk
        compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
    }

    withIosTargets()
    withMacosTargets()

    applyDefaultHierarchyTemplate()

    sourceSets {
        // java.net sockets and SecureRandom, the same on the desktop JVM and Android.
        val jvmCommonMain by creating { dependsOn(commonMain.get()) }
        jvmMain.get().dependsOn(jvmCommonMain)
        androidMain.get().dependsOn(jvmCommonMain)

        commonMain.dependencies {
            api(Libs.Kotlinx.coroutinesCore)
            api(project(":player")) // RemotePlayer is a Player; RemoteHost drives one
            api(project(":kmpHttp:core"))
            api(project(":projectCommon")) // CodedError: refusals and failures carry a code
            implementation(project(":kmpCommon"))
            implementation(project(":kmpHttp:json"))
            implementation(Libs.Okio.core)
        }
    }
}
