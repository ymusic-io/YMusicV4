//! What the service gets instead of the password, which never leaves the device: the lowercase hex of
//! PBKDF2-HMAC-SHA256 over the password's NFKC form. The Kotlin app and the service's web deletion page
//! compute the same value, and the service stores a hash of it: changing anything here locks every account out.

use icu_normalizer::ComposingNormalizerBorrowed;

/// One for all accounts: a log-in names its account by username or by email, so neither can salt it.
const SALT: &[u8] = b"ymusic-account-v1";
const ITERATIONS: u32 = 200_000;

/// Slow on purpose: hundreds of milliseconds of CPU.
pub fn password_hash(password: &str) -> String {
    // So that a letter typed as one character or as a base and its accent is the same password.
    let password = ComposingNormalizerBorrowed::new_nfkc().normalize(password);
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), SALT, ITERATIONS, &mut key);
    hex::encode(key)
}
