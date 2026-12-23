package io.ymusic.remoteplay

import okio.ByteString

/** One connection's ephemeral ECDH key pair on NIST P-256; never stored. */
internal interface KeyExchange {
    /** The public point, uncompressed: `04 ‖ X ‖ Y`, [PUBLIC_KEY_BYTES] long. */
    val publicKey: ByteString

    /**
     * The shared secret with [peerPublicKey] (the x coordinate, 32 bytes); null when that is not an uncompressed
     * point on the curve.
     */
    fun sharedSecret(peerPublicKey: ByteString): ByteString?

    companion object {
        const val PUBLIC_KEY_BYTES = 65
    }
}

internal expect fun newKeyExchange(): KeyExchange

internal expect fun secureRandomBytes(count: Int): ByteArray
