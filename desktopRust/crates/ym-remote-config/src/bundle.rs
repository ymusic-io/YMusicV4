use std::path::PathBuf;
use std::sync::Mutex;

use base64::Engine as _;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use sha2::{Digest, Sha256};
use ym_common::log::{Logger, now_millis};

use crate::config::BundleVersion;

/// A remote JS bundle's authenticity: ECDSA P-256 / SHA-256 over `"<name>:<version>:<sha256 hex>"`.
/// `public_key` is the pinned key (base64 X.509 SubjectPublicKeyInfo), `signature` base64 DER.
/// The name keeps an engine signature from passing as a player one; the version stops an old file
/// being replayed under a newer number. Malformed input is a failed check.
pub fn verify_signature(public_key: &str, name: &str, version: i64, sha256_hex: &str, signature: &str) -> bool {
    let decode = |text: &str| base64::engine::general_purpose::STANDARD.decode(text.trim()).ok();
    let (Some(key), Some(signature)) = (decode(public_key), decode(signature)) else { return false };
    let (Ok(key), Ok(signature)) = (VerifyingKey::from_public_key_der(&key), Signature::from_der(&signature)) else {
        return false;
    };
    key.verify(format!("{name}:{version}:{sha256_hex}").as_bytes(), &signature).is_ok()
}

#[derive(Debug, thiserror::Error)]
pub enum BundleError {
    #[error("bundle download failed: {0}")]
    Download(String),
    #[error("bundle {name} v{version} does not match its signature")]
    Signature { name: String, version: i64 },
    #[error("bundle cache: {0}")]
    Io(#[from] std::io::Error),
}

/// How many bundles that would not boot `rejected` keeps, the newest.
const MAX_REJECTED_BUNDLES: usize = 20;

/// A downloaded remote bundle whose signature checked out.
#[derive(Debug, Clone)]
pub struct VerifiedBundle {
    pub remote: BundleVersion,
    pub source: String,
}

/// The JVM app's `bundle.meta` and `staged.meta` (`DefaultJsSourceProvider`): the version, the time
/// it was stored (epoch ms), the signature and, staged only, the url, one per line.
struct Meta {
    version: i64,
    signature: String,
    url: String,
}

impl Meta {
    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let version = lines.next()?.parse().ok()?;
        lines.next()?.parse::<i64>().ok()?;
        let signature = lines.next().unwrap_or_default().to_owned();
        Some(Self { version, signature, url: lines.next().unwrap_or_default().to_owned() })
    }
}

/// One line of `rejected`: `<version> <sha256 hex> <signature>`.
struct Rejection {
    version: i64,
    sha256: String,
    signature: String,
}

impl Rejection {
    fn parse(line: &str) -> Option<Self> {
        let mut parts = line.split(' ');
        let version = parts.next()?.parse().ok()?;
        let (sha256, signature) = (parts.next()?.to_owned(), parts.next()?.to_owned());
        Some(Self { version, sha256, signature })
    }
}

/// Where an updatable bundle (engine.js, player.js) comes from: the embedded copy is the floor, a
/// cached remote copy rides above it, in the JVM app's folder and format: `bundle.js` +
/// `bundle.meta`, a downloaded one that has not booted yet in `staged.js` + `staged.meta`, and one
/// line per bundle that would not boot in `rejected`. The disk is not trusted: a cached or staged
/// file is re-hashed and its signature re-checked on every read, and a torn or tampered one reads
/// as absent.
pub struct BundleSource {
    /// The signed name: `engine` or `player`.
    name: String,
    /// Blank: no remote bundle is ever trusted.
    public_key: String,
    embedded: (&'static str, i64),
    directory: PathBuf,
    client: reqwest::Client,
    /// Held by every read and write of the files, so no reader sees one half of a write.
    lock: Mutex<()>,
    log: Logger,
}

impl BundleSource {
    pub fn new(
        name: &str,
        public_key: &str,
        embedded: (&'static str, i64),
        directory: PathBuf,
        client: reqwest::Client,
        log: Logger,
    ) -> Self {
        Self {
            name: name.to_owned(),
            public_key: public_key.to_owned(),
            embedded,
            directory,
            client,
            lock: Mutex::new(()),
            log: log.fork("js-source"),
        }
    }

    pub fn embedded(&self) -> (&'static str, i64) {
        self.embedded
    }

    /// The published bundle `remote` this build would take: none without a pinned key, since no remote
    /// bundle is ever trusted then (the JVM DefaultJsSourceProvider.published).
    pub fn published(&self, remote: Option<BundleVersion>) -> Option<BundleVersion> {
        remote.filter(|_| !self.public_key.trim().is_empty())
    }

    /// The cached remote bundle when it verifies and is newer than the embedded one. Blocking.
    pub fn cached(&self) -> Option<(String, i64)> {
        if self.public_key.trim().is_empty() {
            return None;
        }
        let _guard = self.lock.lock().unwrap();
        let meta = Meta::parse(&std::fs::read_to_string(self.directory.join("bundle.meta")).ok()?)?;
        let source = std::fs::read(self.directory.join("bundle.js")).ok()?;
        let digest = hex::encode(Sha256::digest(&source));
        if !verify_signature(&self.public_key, &self.name, meta.version, &digest, &meta.signature) {
            self.log.warn(&format!("R30004 cached {} bundle fails its signature, deleted", self.name), None);
            self.clear();
            return None;
        }
        if meta.version < self.embedded.1 {
            return None;
        }
        Some((String::from_utf8(source).ok()?, meta.version))
    }

    /// Downloads and verifies `remote`; nothing is kept until [`Self::store`] (after it booted).
    pub async fn download(&self, remote: &BundleVersion) -> Result<VerifiedBundle, BundleError> {
        let failed = |error: reqwest::Error| BundleError::Download(error.without_url().to_string());
        let response = self.client.get(&remote.url).send().await.map_err(failed)?;
        if !response.status().is_success() {
            return Err(BundleError::Download(format!("HTTP {}", response.status().as_u16())));
        }
        let bytes = response.bytes().await.map_err(failed)?;
        let digest = hex::encode(Sha256::digest(&bytes));
        if !verify_signature(&self.public_key, &self.name, remote.version, &digest, &remote.signature) {
            return Err(BundleError::Signature { name: self.name.clone(), version: remote.version });
        }
        let source =
            String::from_utf8(bytes.to_vec()).map_err(|_| BundleError::Download("bundle is not UTF-8".into()))?;
        Ok(VerifiedBundle { remote: remote.clone(), source })
    }

    /// Caches a bundle that booted; a staged copy of it or of an older version is dropped. Blocking.
    pub fn store(&self, bundle: &VerifiedBundle) -> Result<(), BundleError> {
        let _guard = self.lock.lock().unwrap();
        std::fs::create_dir_all(&self.directory)?;
        let meta = format!("{}\n{}\n{}\n", bundle.remote.version, now_millis(), bundle.remote.signature);
        let partial = self.directory.join("bundle.js.tmp");
        std::fs::write(&partial, &bundle.source)?;
        std::fs::write(self.directory.join("bundle.meta.tmp"), meta)?;
        std::fs::rename(&partial, self.directory.join("bundle.js"))?;
        std::fs::rename(self.directory.join("bundle.meta.tmp"), self.directory.join("bundle.meta"))?;
        if self.read_meta("staged.meta").is_some_and(|staged| staged.version <= bundle.remote.version) {
            self.drop_staged();
        }
        Ok(())
    }

    /// The staged bundle when it verifies, is newer than the cache and the embedded copy, and was
    /// never rejected; otherwise none, and a stale, broken or rejected one is dropped. Blocking.
    pub fn staged(&self) -> Option<VerifiedBundle> {
        if self.public_key.trim().is_empty() {
            return None;
        }
        let _guard = self.lock.lock().unwrap();
        let bundle = self.read_staged();
        if bundle.is_none() {
            self.drop_staged();
        }
        bundle
    }

    fn read_staged(&self) -> Option<VerifiedBundle> {
        let meta = self.read_meta("staged.meta")?;
        let floor = self.embedded.1.max(self.read_meta("bundle.meta").map_or(i64::MIN, |cached| cached.version));
        if meta.version <= floor {
            return None;
        }
        let source = self.read_file("staged.js")?;
        let digest = hex::encode(Sha256::digest(&source));
        if !verify_signature(&self.public_key, &self.name, meta.version, &digest, &meta.signature) {
            self.log.warn(
                &format!("R30005 staged {} bundle v{} fails its signature, dropped", self.name, meta.version),
                None,
            );
            return None;
        }
        if self.read_rejected().iter().any(|rejection| rejection.version == meta.version && rejection.sha256 == digest)
        {
            return None;
        }
        let remote = BundleVersion { version: meta.version, url: meta.url, signature: meta.signature };
        Some(VerifiedBundle { remote, source: String::from_utf8(source).ok()? })
    }

    /// Keeps `bundle` for [`Self::staged`] until it boots ([`Self::store`]) or will not
    /// ([`Self::reject`]): the next session boots it, in this launch or a later one. Blocking.
    pub fn stage(&self, bundle: &VerifiedBundle) -> Result<(), BundleError> {
        let _guard = self.lock.lock().unwrap();
        self.write_atomically("staged.js", bundle.source.as_bytes())?;
        let remote = &bundle.remote;
        let meta = format!("{}\n{}\n{}\n{}\n", remote.version, now_millis(), remote.signature, remote.url);
        self.write_atomically("staged.meta", meta.as_bytes())
    }

    /// Whether `remote` once failed to boot here ([`Self::reject`]): it is not downloaded again. Blocking.
    pub fn is_rejected(&self, remote: &BundleVersion) -> bool {
        let _guard = self.lock.lock().unwrap();
        self.read_rejected()
            .iter()
            .any(|rejection| rejection.version == remote.version && rejection.signature == remote.signature)
    }

    /// `bundle` failed to boot: it leaves staging and is never staged or booted here again. Blocking.
    pub fn reject(&self, bundle: &VerifiedBundle) -> Result<(), BundleError> {
        let _guard = self.lock.lock().unwrap();
        let mut kept = self.read_rejected();
        kept.push(Rejection {
            version: bundle.remote.version,
            sha256: hex::encode(Sha256::digest(bundle.source.as_bytes())),
            signature: bundle.remote.signature.clone(),
        });
        let text: String = kept[kept.len().saturating_sub(MAX_REJECTED_BUNDLES)..]
            .iter()
            .map(|rejection| format!("{} {} {}\n", rejection.version, rejection.sha256, rejection.signature))
            .collect();
        self.write_atomically("rejected", text.as_bytes())?;
        if self.read_meta("staged.meta").is_some_and(|staged| staged.version == bundle.remote.version) {
            self.drop_staged();
        }
        Ok(())
    }

    fn read_file(&self, name: &str) -> Option<Vec<u8>> {
        match std::fs::read(self.directory.join(name)) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                self.log.warn(&format!("{} bundle file {name} unreadable, treated as absent", self.name), Some(&error));
                None
            }
        }
    }

    fn read_meta(&self, name: &str) -> Option<Meta> {
        Meta::parse(&String::from_utf8(self.read_file(name)?).ok()?)
    }

    fn read_rejected(&self) -> Vec<Rejection> {
        let Some(bytes) = self.read_file("rejected") else { return Vec::new() };
        String::from_utf8_lossy(&bytes).lines().filter_map(Rejection::parse).collect()
    }

    fn write_atomically(&self, name: &str, bytes: &[u8]) -> Result<(), BundleError> {
        std::fs::create_dir_all(&self.directory)?;
        let partial = self.directory.join(format!("{name}.tmp"));
        std::fs::write(&partial, bytes)?;
        std::fs::rename(&partial, self.directory.join(name))?;
        Ok(())
    }

    fn drop_staged(&self) {
        let _ = std::fs::remove_file(self.directory.join("staged.js"));
        let _ = std::fs::remove_file(self.directory.join("staged.meta"));
    }

    fn clear(&self) {
        let _ = std::fs::remove_file(self.directory.join("bundle.js"));
        let _ = std::fs::remove_file(self.directory.join("bundle.meta"));
    }
}
