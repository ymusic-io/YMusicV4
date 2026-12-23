use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};

/// The public point, uncompressed: `04 ‖ X ‖ Y`.
pub(crate) const PUBLIC_KEY_BYTES: usize = 65;
const UNCOMPRESSED: u8 = 4;

/// One connection's ephemeral ECDH key pair on NIST P-256; never stored.
pub(crate) struct KeyExchange {
    secret: SecretKey,
    pub public_key: Vec<u8>,
}

impl KeyExchange {
    pub fn new() -> KeyExchange {
        let secret = loop {
            let candidate = secure_random_bytes(32);
            // A draw outside 1..n-1 is drawn again, as the platform generators do.
            if let Ok(secret) = SecretKey::from_slice(&candidate) {
                break secret;
            }
        };
        let public_key = secret.public_key().to_encoded_point(false).as_bytes().to_vec();
        KeyExchange { secret, public_key }
    }

    /// The shared secret with `peer_public_key` (the x coordinate, 32 bytes); `None` when that is not an uncompressed
    /// point on the curve.
    pub fn shared_secret(&self, peer_public_key: &[u8]) -> Option<Vec<u8>> {
        if peer_public_key.len() != PUBLIC_KEY_BYTES || peer_public_key[0] != UNCOMPRESSED {
            return None;
        }
        let peer = PublicKey::from_sec1_bytes(peer_public_key).ok()?;
        let shared = p256::ecdh::diffie_hellman(self.secret.to_nonzero_scalar(), peer.as_affine());
        Some(shared.raw_secret_bytes().to_vec())
    }
}

pub(crate) fn secure_random_bytes(count: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; count];
    getrandom::getrandom(&mut bytes).expect("the OS random source failed");
    bytes
}
