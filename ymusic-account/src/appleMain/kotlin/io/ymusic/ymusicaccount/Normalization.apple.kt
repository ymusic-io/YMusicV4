package io.ymusic.ymusicaccount

import kotlinx.cinterop.BetaInteropApi
import platform.Foundation.NSString
import platform.Foundation.create
import platform.Foundation.precomposedStringWithCanonicalMapping
import platform.Foundation.precomposedStringWithCompatibilityMapping

@OptIn(BetaInteropApi::class)
internal actual fun String.nfkc(): String = NSString.create(string = this).precomposedStringWithCompatibilityMapping

@OptIn(BetaInteropApi::class)
internal actual fun String.nfc(): String = NSString.create(string = this).precomposedStringWithCanonicalMapping
