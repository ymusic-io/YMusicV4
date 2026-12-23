package io.ymusic.remoteplay

import okio.Buffer
import okio.ByteString
import okio.ByteString.Companion.toByteString
import java.math.BigInteger
import java.security.GeneralSecurityException
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.SecureRandom
import java.security.interfaces.ECPublicKey
import java.security.spec.ECFieldFp
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPublicKeySpec
import javax.crypto.KeyAgreement

internal actual fun secureRandomBytes(count: Int): ByteArray = ByteArray(count).also { SecureRandom().nextBytes(it) }

internal actual fun newKeyExchange(): KeyExchange = JvmKeyExchange()

private class JvmKeyExchange : KeyExchange {
    private val pair = KeyPairGenerator.getInstance("EC").apply { initialize(ECGenParameterSpec("secp256r1")) }.generateKeyPair()
    private val curve = (pair.public as ECPublicKey).params

    override val publicKey: ByteString = (pair.public as ECPublicKey).w.let { point ->
        Buffer().writeByte(UNCOMPRESSED).write(coordinate(point.affineX)).write(coordinate(point.affineY)).readByteString()
    }

    override fun sharedSecret(peerPublicKey: ByteString): ByteString? {
        if (peerPublicKey.size != KeyExchange.PUBLIC_KEY_BYTES || peerPublicKey[0].toInt() != UNCOMPRESSED) return null
        val x = BigInteger(1, peerPublicKey.substring(1, 1 + COORDINATE_BYTES).toByteArray())
        val y = BigInteger(1, peerPublicKey.substring(1 + COORDINATE_BYTES).toByteArray())
        if (!onCurve(x, y)) return null
        return try {
            val peer = KeyFactory.getInstance("EC").generatePublic(ECPublicKeySpec(ECPoint(x, y), curve))
            val agreement = KeyAgreement.getInstance("ECDH")
            agreement.init(pair.private)
            agreement.doPhase(peer, true)
            agreement.generateSecret().toByteString()
        } catch (_: GeneralSecurityException) {
            // The provider's own verdict on the point; the caller ends the connection either way.
            null
        }
    }

    /** `y² = x³ + ax + b (mod p)` with both coordinates in the field: the uncompressed form has no point at infinity. */
    private fun onCurve(x: BigInteger, y: BigInteger): Boolean {
        val p = (curve.curve.field as ECFieldFp).p
        if (x >= p || y >= p) return false
        val right = x.pow(3).add(curve.curve.a.multiply(x)).add(curve.curve.b).mod(p)
        return y.multiply(y).mod(p) == right
    }

    private fun coordinate(value: BigInteger): ByteArray {
        val bytes = value.toByteArray()
        val out = ByteArray(COORDINATE_BYTES)
        val count = minOf(bytes.size, COORDINATE_BYTES)
        bytes.copyInto(out, COORDINATE_BYTES - count, bytes.size - count, bytes.size)
        return out
    }

    private companion object {
        const val UNCOMPRESSED = 4
        const val COORDINATE_BYTES = 32
    }
}
