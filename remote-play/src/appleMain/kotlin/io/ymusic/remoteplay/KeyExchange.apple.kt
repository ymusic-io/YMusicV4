package io.ymusic.remoteplay

import kotlinx.cinterop.ExperimentalForeignApi
import kotlinx.cinterop.IntVar
import kotlinx.cinterop.addressOf
import kotlinx.cinterop.alloc
import kotlinx.cinterop.convert
import kotlinx.cinterop.memScoped
import kotlinx.cinterop.ptr
import kotlinx.cinterop.readBytes
import kotlinx.cinterop.reinterpret
import kotlinx.cinterop.usePinned
import kotlinx.cinterop.value
import okio.ByteString
import okio.ByteString.Companion.toByteString
import platform.CoreFoundation.CFDataCreate
import platform.CoreFoundation.CFDataGetBytePtr
import platform.CoreFoundation.CFDataGetLength
import platform.CoreFoundation.CFDataRef
import platform.CoreFoundation.CFDictionaryCreateMutable
import platform.CoreFoundation.CFDictionarySetValue
import platform.CoreFoundation.CFNumberCreate
import platform.CoreFoundation.CFRelease
import platform.CoreFoundation.kCFNumberSInt32Type
import platform.CoreFoundation.kCFTypeDictionaryKeyCallBacks
import platform.CoreFoundation.kCFTypeDictionaryValueCallBacks
import platform.Security.SecKeyCopyExternalRepresentation
import platform.Security.SecKeyCopyKeyExchangeResult
import platform.Security.SecKeyCopyPublicKey
import platform.Security.SecKeyCreateRandomKey
import platform.Security.SecKeyCreateWithData
import platform.Security.SecKeyRef
import platform.Security.SecRandomCopyBytes
import platform.Security.errSecSuccess
import platform.Security.kSecAttrKeyClass
import platform.Security.kSecAttrKeyClassPublic
import platform.Security.kSecAttrKeySizeInBits
import platform.Security.kSecAttrKeyType
import platform.Security.kSecAttrKeyTypeECSECPrimeRandom
import platform.Security.kSecKeyAlgorithmECDHKeyExchangeStandard
import platform.Security.kSecRandomDefault
import kotlin.experimental.ExperimentalNativeApi
import kotlin.native.ref.createCleaner

@OptIn(ExperimentalForeignApi::class)
internal actual fun secureRandomBytes(count: Int): ByteArray {
    val bytes = ByteArray(count)
    val status = bytes.usePinned { pinned -> SecRandomCopyBytes(kSecRandomDefault, count.convert(), pinned.addressOf(0)) }
    check(status == errSecSuccess) { "SecRandomCopyBytes $status" }
    return bytes
}

internal actual fun newKeyExchange(): KeyExchange = AppleKeyExchange()

@OptIn(ExperimentalForeignApi::class, ExperimentalNativeApi::class)
private class AppleKeyExchange : KeyExchange {
    private val privateKey: SecKeyRef = memScoped {
        val bits = alloc<IntVar>().apply { value = P256_BITS }
        val size = CFNumberCreate(null, kCFNumberSInt32Type, bits.ptr)
        val attributes = CFDictionaryCreateMutable(null, 2, kCFTypeDictionaryKeyCallBacks.ptr, kCFTypeDictionaryValueCallBacks.ptr)
        CFDictionarySetValue(attributes, kSecAttrKeyType, kSecAttrKeyTypeECSECPrimeRandom)
        CFDictionarySetValue(attributes, kSecAttrKeySizeInBits, size)
        try {
            checkNotNull(SecKeyCreateRandomKey(attributes, null)) { "no P-256 key pair" }
        } finally {
            CFRelease(attributes)
            CFRelease(size)
        }
    }

    @Suppress("unused")
    private val cleaner = createCleaner(privateKey) { CFRelease(it) }

    override val publicKey: ByteString = run {
        val public = checkNotNull(SecKeyCopyPublicKey(privateKey)) { "no public key" }
        // The X9.63 form of a P-256 public key is the uncompressed point.
        val point = SecKeyCopyExternalRepresentation(public, null)
        CFRelease(public)
        checkNotNull(point) { "no public point" }.consume()
    }

    // SecKeyCreateWithData refuses a point that is not on the curve.
    override fun sharedSecret(peerPublicKey: ByteString): ByteString? {
        if (peerPublicKey.size != KeyExchange.PUBLIC_KEY_BYTES || peerPublicKey[0].toInt() != UNCOMPRESSED) return null
        val point = peerPublicKey.toByteArray().usePinned { CFDataCreate(null, it.addressOf(0).reinterpret(), it.get().size.convert()) } ?: return null
        val attributes = CFDictionaryCreateMutable(null, 2, kCFTypeDictionaryKeyCallBacks.ptr, kCFTypeDictionaryValueCallBacks.ptr)
        CFDictionarySetValue(attributes, kSecAttrKeyType, kSecAttrKeyTypeECSECPrimeRandom)
        CFDictionarySetValue(attributes, kSecAttrKeyClass, kSecAttrKeyClassPublic)
        val peer = SecKeyCreateWithData(point, attributes, null)
        val parameters = CFDictionaryCreateMutable(null, 0, kCFTypeDictionaryKeyCallBacks.ptr, kCFTypeDictionaryValueCallBacks.ptr)
        try {
            if (peer == null) return null
            return SecKeyCopyKeyExchangeResult(privateKey, kSecKeyAlgorithmECDHKeyExchangeStandard, peer, parameters, null)?.consume()
        } finally {
            peer?.let { CFRelease(it) }
            CFRelease(parameters)
            CFRelease(attributes)
            CFRelease(point)
        }
    }

    private fun CFDataRef.consume(): ByteString {
        val length = CFDataGetLength(this).toInt()
        val bytes = CFDataGetBytePtr(this)?.readBytes(length) ?: ByteArray(0)
        CFRelease(this)
        return bytes.toByteString()
    }

    private companion object {
        const val P256_BITS = 256
        const val UNCOMPRESSED = 4
    }
}
