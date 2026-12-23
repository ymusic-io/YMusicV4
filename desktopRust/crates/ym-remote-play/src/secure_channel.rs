use std::collections::VecDeque;
use std::io::Write;
use std::sync::{Arc, Mutex};

use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::byte_pipe::BytePipe;
use crate::error::{PipeError, PipeResult, RemoteVersionGap};
use crate::json::{self, JsonObject};
use crate::key_exchange::{KeyExchange, PUBLIC_KEY_BYTES, secure_random_bytes};
use crate::outbox::Outbox;

/// Which end of a connection this device is: the phone commands, the TV or desktop plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Controller,
    Host,
}

impl Role {
    fn wire(self) -> &'static str {
        match self {
            Role::Controller => "controller",
            Role::Host => "host",
        }
    }
}

/// The newest wire version this build speaks: the generation of the frames, the key derivation and the sealing. It
/// goes up only for a change an older peer cannot parse at all; features are capabilities, never versions.
pub const VERSION: i32 = 1;

/// The oldest wire version this build still speaks.
pub const MIN_VERSION: i32 = 1;

/// What separates this build from a peer speaking `peer_min..=peer_version`; `None` when they share a version.
pub fn version_gap(peer_version: i32, peer_min: i32) -> Option<RemoteVersionGap> {
    if peer_version < MIN_VERSION {
        Some(RemoteVersionGap::PeerTooOld)
    } else if peer_min > VERSION {
        Some(RemoteVersionGap::ThisTooOld)
    } else {
        None
    }
}

pub(crate) const TYPE_HELLO: u8 = 1;
const TYPE_SEALED: u8 = 2;
const TYPE_SEALED_MORE: u8 = 3;

const NONCE_BYTES: usize = 16;
pub(crate) const KEY_BYTES: usize = 32;
const TAG_BYTES: usize = 16;

/// The plaintext one frame carries at most; half the pipe's frame limit.
const CHUNK_BYTES: usize = 128 * 1024;
pub(crate) const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

const PACK_PLAIN: u8 = 0;
const PACK_DEFLATE: u8 = 1;

/// A batch stops growing here, far under [`MAX_MESSAGE_BYTES`]; a single message may be longer.
const MAX_BATCH_CHARS: usize = 256 * 1024;

/// A shorter message gains nothing from deflate.
const DEFLATE_FROM_BYTES: usize = 512;
const DEFLATE_LEVEL: u32 = 6;
const INFLATE_STEP_BYTES: usize = 64 * 1024;

/// Sealed frames of an earlier session that may still arrive before the peer's hello on a relay.
const MAX_STALE_FRAMES: usize = 64;

const KEY_LABEL: &str = "ymusic remote-play v1";

fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
    for part in parts {
        mac.update(part);
    }
    mac.finalize().into_bytes().into()
}

/// One direction's frames under its two keys. A frame is `type ‖ ciphertext ‖ tag`: the plaintext XORed with the
/// keystream `HMAC-SHA256(enc_key, counter₆₄ ‖ block₃₂)`, and the first [`TAG_BYTES`] of
/// `HMAC-SHA256(mac_key, type ‖ counter₆₄ ‖ ciphertext)`. The counter starts at 0, goes up by one per frame and never
/// travels: a lost, repeated or reordered frame fails its tag.
pub(crate) struct FrameCipher {
    enc_key: [u8; 32],
    mac_key: [u8; 32],
    counter: i64,
}

impl FrameCipher {
    fn new(enc_key: [u8; 32], mac_key: [u8; 32]) -> Self {
        Self { enc_key, mac_key, counter: 0 }
    }

    fn seal(&mut self, frame_type: u8, plaintext: &[u8]) -> Vec<u8> {
        let ciphertext = self.keystream_xor(plaintext);
        let tag = self.tag(frame_type, &ciphertext);
        self.counter += 1;
        let mut frame = Vec::with_capacity(1 + ciphertext.len() + TAG_BYTES);
        frame.push(frame_type);
        frame.extend_from_slice(&ciphertext);
        frame.extend_from_slice(&tag);
        frame
    }

    /// The plaintext of `frame`, or `None` when its tag is wrong for this direction's next counter.
    fn open(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        if frame.len() < 1 + TAG_BYTES {
            return None;
        }
        let ciphertext = &frame[1..frame.len() - TAG_BYTES];
        let expected = self.tag(frame[0], ciphertext);
        let difference = expected
            .iter()
            .zip(&frame[frame.len() - TAG_BYTES..])
            .fold(0u8, |difference, (left, right)| difference | (left ^ right));
        if difference != 0 {
            return None;
        }
        let plaintext = self.keystream_xor(ciphertext);
        self.counter += 1;
        Some(plaintext)
    }

    fn tag(&self, frame_type: u8, ciphertext: &[u8]) -> [u8; TAG_BYTES] {
        let full = hmac_sha256(&self.mac_key, &[&[frame_type], &self.counter.to_be_bytes(), ciphertext]);
        let mut tag = [0u8; TAG_BYTES];
        tag.copy_from_slice(&full[..TAG_BYTES]);
        tag
    }

    fn keystream_xor(&self, data: &[u8]) -> Vec<u8> {
        let mut bytes = data.to_vec();
        for (block_index, chunk) in bytes.chunks_mut(32).enumerate() {
            let keystream =
                hmac_sha256(&self.enc_key, &[&self.counter.to_be_bytes(), &(block_index as i32).to_be_bytes()]);
            for (byte, key) in chunk.iter_mut().zip(keystream) {
                *byte ^= key;
            }
        }
        bytes
    }
}

/// The sealed message channel over a [`BytePipe`], after the handshake ([`Self::open`]). What is sealed is a UTF-8
/// JSON document behind one byte that says how it is packed: one message (an object) or several in order (an array
/// of them, [`messages_of`]). One longer than [`CHUNK_BYTES`] travels as several frames, every one but the last
/// marked [`TYPE_SEALED_MORE`]. A frame that does not open ends the channel.
pub(crate) struct SecureChannel {
    pipe: Arc<dyn BytePipe>,
    send_cipher: tokio::sync::Mutex<FrameCipher>,
    receive_cipher: Mutex<FrameCipher>,
    /// The wire version the session runs at: the highest both hellos speak.
    #[allow(dead_code)]
    pub version: i32,
}

impl SecureChannel {
    pub async fn send(&self, message: &str) -> PipeResult<()> {
        let bytes = pack(message);
        // One message's frames stay together and in counter order.
        let mut cipher = self.send_cipher.lock().await;
        let mut offset = 0;
        loop {
            let end = bytes.len().min(offset + CHUNK_BYTES);
            let frame_type = if end < bytes.len() { TYPE_SEALED_MORE } else { TYPE_SEALED };
            let frame = cipher.seal(frame_type, &bytes[offset..end]);
            self.pipe.write(frame).await?;
            offset = end;
            if offset >= bytes.len() {
                return Ok(());
            }
        }
    }

    /// Sends what `outbox` holds until it closes, failing with what closed it. Everything waiting when a send ends
    /// goes out as one document of at most `max_batch` messages, so a pipe that makes its sender wait (the relay
    /// budget) carries fewer, fuller frames. `encode` is asked once per item, in order, for the messages it sends,
    /// none or several.
    pub async fn send_all<T>(
        &self,
        outbox: &Outbox<T>,
        max_batch: usize,
        mut encode: impl FnMut(T) -> Vec<String>,
    ) -> PipeResult<()> {
        let mut ready: VecDeque<String> = VecDeque::new();
        loop {
            let mut batch: Vec<String> = Vec::new();
            let mut size = 0;
            while batch.len() < max_batch {
                let Some(message) = ready.front() else {
                    let next = if batch.is_empty() { Some(outbox.receive().await) } else { outbox.try_receive() };
                    let item = match next {
                        Some(Err(failure)) => return Err(failure),
                        Some(Ok(None)) if batch.is_empty() => return Ok(()),
                        Some(Ok(Some(item))) => item,
                        Some(Ok(None)) | None => break,
                    };
                    ready.extend(encode(item));
                    continue;
                };
                let length = utf16_len(message);
                if !batch.is_empty() && size + length > MAX_BATCH_CHARS {
                    break;
                }
                batch.extend(ready.pop_front());
                size += length;
            }
            if batch.len() == 1 {
                self.send(&batch[0]).await?;
            } else if !batch.is_empty() {
                self.send(&format!("[{}]", batch.join(","))).await?;
            }
        }
    }

    /// The next document ([`messages_of`]); `None` once the peer ended the pipe.
    pub async fn receive(&self) -> PipeResult<Option<String>> {
        let mut message: Vec<u8> = Vec::new();
        loop {
            let Some(frame) = self.pipe.read().await? else { return Ok(None) };
            let frame_type = frame.first().copied().unwrap_or(0);
            if frame_type != TYPE_SEALED && frame_type != TYPE_SEALED_MORE {
                return Err(PipeError::protocol(format!("unexpected frame type {frame_type} in a session")));
            }
            let plaintext = self
                .receive_cipher
                .lock()
                .unwrap()
                .open(&frame)
                .ok_or_else(|| PipeError::protocol("a frame did not open"))?;
            message.extend_from_slice(&plaintext);
            if message.len() > MAX_MESSAGE_BYTES {
                return Err(PipeError::protocol(format!("message over {MAX_MESSAGE_BYTES} bytes")));
            }
            if frame_type == TYPE_SEALED {
                return unpack(&message).map(Some);
            }
        }
    }

    pub fn close(&self) {
        self.pipe.close();
    }

    /// The handshake: sends this end's clear hello (a nonce and a fresh P-256 public key), waits for the peer's, and
    /// derives the two directions' keys from the ECDH secret, `key`, and both hellos whole, so a hello changed on the
    /// way leaves the ends with different keys. `key` is what a stranger on the network lacks; the fresh key pairs keep a recorded session closed to one who learns `key` later. It proves
    /// nothing yet: a peer without `key` is found out by its first sealed frame. The caller bounds the wait.
    pub async fn open(pipe: Arc<dyn BytePipe>, key: &[u8], role: Role) -> PipeResult<SecureChannel> {
        assert_eq!(key.len(), KEY_BYTES, "key of {} bytes", key.len());
        let exchange = KeyExchange::new();
        let nonce = secure_random_bytes(NONCE_BYTES);
        let hello = json!({
            "v": VERSION,
            "min": MIN_VERSION,
            "role": role.wire(),
            "nonce": json::encode_base64_url(&nonce),
            "pub": json::encode_base64_url(&exchange.public_key),
        });
        let mut frame = vec![TYPE_HELLO];
        frame.extend_from_slice(hello.to_string().as_bytes());
        let digest = Sha256::digest(&frame).into();
        pipe.write(frame).await?;
        let mut stale = 0;
        loop {
            // The peer went away, which says nothing of what it speaks.
            let frame = pipe.read().await?.ok_or_else(|| PipeError::closed("closed before the hello"))?;
            match frame.first().copied().unwrap_or(0) {
                TYPE_HELLO => {
                    let expected = if role == Role::Controller { Role::Host } else { Role::Controller };
                    let peer = read_hello(&frame, expected)?;
                    if let Some(gap) = version_gap(peer.version, peer.min) {
                        return Err(PipeError::Version {
                            gap,
                            detail: format!(
                                "no common version: the peer speaks {}..{}, this build {MIN_VERSION}..{VERSION}",
                                peer.min, peer.version
                            ),
                        });
                    }
                    let shared = exchange
                        .shared_secret(&peer.public_key)
                        .ok_or_else(|| PipeError::protocol("the hello's public key is not a P-256 point"))?;
                    let mine =
                        Hello { version: VERSION, min: MIN_VERSION, nonce, public_key: exchange.public_key, digest };
                    let (controller, host) = if role == Role::Controller { (&mine, &peer) } else { (&peer, &mine) };
                    let master = hmac_sha256(
                        key,
                        &[
                            KEY_LABEL.as_bytes(),
                            &shared,
                            &controller.nonce,
                            &host.nonce,
                            &controller.public_key,
                            &host.public_key,
                            &controller.digest,
                            &host.digest,
                        ],
                    );
                    let derive = |label: &str| hmac_sha256(&master, &[label.as_bytes()]);
                    let to_host = FrameCipher::new(derive("c2h enc"), derive("c2h mac"));
                    let to_controller = FrameCipher::new(derive("h2c enc"), derive("h2c mac"));
                    let (send, receive) = match role {
                        Role::Controller => (to_host, to_controller),
                        Role::Host => (to_controller, to_host),
                    };
                    return Ok(SecureChannel {
                        pipe,
                        send_cipher: tokio::sync::Mutex::new(send),
                        receive_cipher: Mutex::new(receive),
                        version: VERSION.min(peer.version),
                    });
                }
                TYPE_SEALED | TYPE_SEALED_MORE => {
                    stale += 1;
                    if stale > MAX_STALE_FRAMES {
                        return Err(PipeError::protocol(format!("no hello in {stale} frames")));
                    }
                }
                _ => return Err(PipeError::protocol("not a remote-play frame")),
            }
        }
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

struct Hello {
    version: i32,
    min: i32,
    nonce: Vec<u8>,
    public_key: Vec<u8>,
    /// SHA-256 of the hello as it crossed the pipe, byte for byte.
    digest: [u8; 32],
}

fn read_hello(frame: &[u8], expected: Role) -> PipeResult<Hello> {
    let text = String::from_utf8_lossy(&frame[1..]);
    let parsed: Value =
        serde_json::from_str(&text).map_err(|error| PipeError::protocol(format!("unreadable hello: {error}")))?;
    let Value::Object(hello) = parsed else { return Err(PipeError::protocol("hello is not an object")) };
    let version = json::int(&hello, "v")
        .filter(|version| *version >= 1)
        .ok_or_else(|| PipeError::protocol("hello without a version"))?;
    if json::string(&hello, "role").as_deref() != Some(expected.wire()) {
        return Err(PipeError::protocol("hello from the wrong role"));
    }
    let nonce = json::string(&hello, "nonce")
        .and_then(|nonce| json::decode_base64(&nonce))
        .filter(|nonce| nonce.len() == NONCE_BYTES)
        .ok_or_else(|| PipeError::protocol(format!("hello without a {NONCE_BYTES}-byte nonce")))?;
    let public_key = json::string(&hello, "pub")
        .and_then(|key| json::decode_base64(&key))
        .filter(|key| key.len() == PUBLIC_KEY_BYTES)
        .ok_or_else(|| PipeError::protocol(format!("hello without a {PUBLIC_KEY_BYTES}-byte public key")))?;
    // A hello that names no minimum speaks its one version only.
    let min = json::int(&hello, "min").filter(|min| (1..=version).contains(min)).unwrap_or(version);
    Ok(Hello { version, min, nonce, public_key, digest: Sha256::digest(frame).into() })
}

/// The messages of one sealed document, in order: itself when it is an object, its objects when it is an array.
/// Fails when it is not JSON.
pub(crate) fn messages_of(document: &str) -> Result<Vec<JsonObject>, serde_json::Error> {
    Ok(match serde_json::from_str::<Value>(document)? {
        Value::Object(message) => vec![message],
        Value::Array(messages) => messages
            .into_iter()
            .filter_map(|message| match message {
                Value::Object(message) => Some(message),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    })
}

/// `message` as it is sealed: raw DEFLATE (RFC 1951) when that is the smaller form.
pub(crate) fn pack(message: &str) -> Vec<u8> {
    let json = message.as_bytes();
    if json.len() >= DEFLATE_FROM_BYTES {
        let mut encoder =
            flate2::write::DeflateEncoder::new(vec![PACK_DEFLATE], flate2::Compression::new(DEFLATE_LEVEL));
        let deflated = encoder.write_all(json).and_then(|()| encoder.finish());
        if let Ok(deflated) = deflated
            && deflated.len() < json.len()
        {
            return deflated;
        }
    }
    let mut packed = Vec::with_capacity(1 + json.len());
    packed.push(PACK_PLAIN);
    packed.extend_from_slice(json);
    packed
}

pub(crate) fn unpack(packed: &[u8]) -> PipeResult<String> {
    let Some((&packing, body)) = packed.split_first() else { return Err(PipeError::protocol("empty message")) };
    match packing {
        PACK_PLAIN => Ok(String::from_utf8_lossy(body).into_owned()),
        PACK_DEFLATE => {
            let mut inflater = flate2::Decompress::new(false);
            let mut json = Vec::new();
            let mut step = vec![0u8; INFLATE_STEP_BYTES];
            loop {
                let (read_before, written_before) = (inflater.total_in(), inflater.total_out());
                let input = &body[(read_before as usize).min(body.len())..];
                let status = inflater
                    .decompress(input, &mut step, flate2::FlushDecompress::None)
                    .map_err(|error| PipeError::protocol(format!("a message did not inflate: {error}")))?;
                let written = (inflater.total_out() - written_before) as usize;
                json.extend_from_slice(&step[..written]);
                if json.len() > MAX_MESSAGE_BYTES {
                    return Err(PipeError::protocol(format!("message over {MAX_MESSAGE_BYTES} bytes")));
                }
                if status == flate2::Status::StreamEnd {
                    break;
                }
                if written == 0 && inflater.total_in() == read_before {
                    return Err(PipeError::protocol("a message did not inflate: source exhausted prematurely"));
                }
            }
            Ok(String::from_utf8_lossy(&json).into_owned())
        }
        other => Err(PipeError::protocol(format!("unknown message packing {other}"))),
    }
}
