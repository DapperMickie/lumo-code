//! Verifiable agent traces.
//!
//! A trace is an append-only list of [`Entry`] values. Each entry commits to its
//! predecessor via `prev`, and its own `hash` is SHA-256 over the canonical JSON
//! of `{seq, ts, prev, kind, body}`. Periodically a `checkpoint` entry is
//! appended which carries an Ed25519 signature over the head hash, binding the
//! chain up to that point to a session key.
//!
//! The format is deliberately plain JSON so the web viewer can verify it too.

mod canonical;

pub use canonical::canonical_json;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
pub const CHECKPOINT_KIND: &str = "checkpoint";
pub const SESSION_KIND: &str = "session";
const SIGNATURE_DOMAIN: &str = "lumo.code.trace.v1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub seq: u64,
    /// Unix time in milliseconds.
    pub ts: u64,
    pub prev: String,
    pub kind: String,
    pub body: Value,
    pub hash: String,
}

impl Entry {
    pub fn compute_hash(&self) -> String {
        hash_parts(self.seq, self.ts, &self.prev, &self.kind, &self.body)
    }
}

fn hash_parts(seq: u64, ts: u64, prev: &str, kind: &str, body: &Value) -> String {
    let material = json!({ "seq": seq, "ts": ts, "prev": prev, "kind": kind, "body": body });
    hex::encode(Sha256::digest(canonical_json(&material).as_bytes()))
}

fn signing_message(session_id: &str, seq: u64, head: &str) -> Vec<u8> {
    format!("{SIGNATURE_DOMAIN}\n{session_id}\n{seq}\n{head}").into_bytes()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointBody {
    /// Sequence number of the entry being signed (the one right before this checkpoint).
    pub signed_seq: u64,
    pub signed_head: String,
    pub public_key: String,
    pub signature: String,
}

/// Appends entries to a chain, tracking the head.
#[derive(Debug, Clone)]
pub struct ChainWriter {
    session_id: String,
    next_seq: u64,
    head: String,
}

impl ChainWriter {
    pub fn new(session_id: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            next_seq: 0,
            head: GENESIS.to_string(),
        }
    }

    /// Continue an existing chain. The caller should [`verify`] it first.
    pub fn resume(session_id: impl Into<String>, entries: &[Entry]) -> Self {
        let mut w = Self::new(session_id);
        if let Some(last) = entries.last() {
            w.next_seq = last.seq + 1;
            w.head = last.hash.clone();
        }
        w
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn head(&self) -> &str {
        &self.head
    }

    pub fn len(&self) -> u64 {
        self.next_seq
    }

    pub fn is_empty(&self) -> bool {
        self.next_seq == 0
    }

    pub fn append(&mut self, ts: u64, kind: impl Into<String>, body: Value) -> Entry {
        let kind = kind.into();
        let hash = hash_parts(self.next_seq, ts, &self.head, &kind, &body);
        let entry = Entry {
            seq: self.next_seq,
            ts,
            prev: self.head.clone(),
            kind,
            body,
            hash,
        };
        self.next_seq += 1;
        self.head = entry.hash.clone();
        entry
    }

    /// Sign the current head. Returns `None` for an empty chain.
    pub fn checkpoint(&mut self, ts: u64, key: &SigningKey) -> Option<Entry> {
        let signed_seq = self.next_seq.checked_sub(1)?;
        let sig = key.sign(&signing_message(&self.session_id, signed_seq, &self.head));
        let body = CheckpointBody {
            signed_seq,
            signed_head: self.head.clone(),
            public_key: hex::encode(key.verifying_key().as_bytes()),
            signature: hex::encode(sig.to_bytes()),
        };
        Some(self.append(ts, CHECKPOINT_KIND, serde_json::to_value(body).ok()?))
    }
}

#[derive(Debug, thiserror::Error, Clone, PartialEq)]
pub enum Problem {
    #[error("entry {seq}: expected seq {expected}")]
    Sequence { seq: u64, expected: u64 },
    #[error("entry {seq}: prev does not match previous hash")]
    BrokenLink { seq: u64 },
    #[error("entry {seq}: hash mismatch (content was modified)")]
    HashMismatch { seq: u64 },
    #[error("entry {seq}: malformed checkpoint")]
    MalformedCheckpoint { seq: u64 },
    #[error("entry {seq}: checkpoint signs a head that is not the preceding entry")]
    CheckpointHead { seq: u64 },
    #[error("entry {seq}: invalid checkpoint signature")]
    BadSignature { seq: u64 },
    #[error("first entry is not a session header")]
    MissingHeader,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub session_id: Option<String>,
    pub entries: u64,
    pub head: Option<String>,
    pub checkpoints: u64,
    /// Highest seq covered by a valid signature.
    pub signed_through: Option<u64>,
    /// Distinct public keys (hex) that produced valid checkpoints.
    pub signers: Vec<String>,
    pub problems: Vec<Problem>,
}

impl Report {
    pub fn is_valid(&self) -> bool {
        self.problems.is_empty()
    }

    /// Entries after the last valid checkpoint (they are chained but unsigned).
    pub fn unsigned_tail(&self) -> u64 {
        match self.signed_through {
            // +1 for the checkpoint entry itself.
            Some(s) => self.entries.saturating_sub(s + 2),
            None => self.entries,
        }
    }
}

/// Verify a whole chain. The first entry must be a `session` header whose body
/// contains `session_id`; that id is bound into every checkpoint signature.
pub fn verify(entries: &[Entry]) -> Report {
    let mut report = Report {
        entries: entries.len() as u64,
        ..Default::default()
    };
    let Some(first) = entries.first() else {
        report.problems.push(Problem::MissingHeader);
        return report;
    };
    let session_id = match (
        first.kind.as_str(),
        first.body.get("session_id").and_then(Value::as_str),
    ) {
        (SESSION_KIND, Some(id)) => id.to_string(),
        _ => {
            report.problems.push(Problem::MissingHeader);
            return report;
        }
    };
    report.session_id = Some(session_id.clone());

    let mut prev_hash = GENESIS.to_string();
    for (i, e) in entries.iter().enumerate() {
        let expected = i as u64;
        if e.seq != expected {
            report.problems.push(Problem::Sequence {
                seq: e.seq,
                expected,
            });
        }
        if e.prev != prev_hash {
            report.problems.push(Problem::BrokenLink { seq: e.seq });
        }
        if e.compute_hash() != e.hash {
            report.problems.push(Problem::HashMismatch { seq: e.seq });
        }
        if e.kind == CHECKPOINT_KIND {
            report.checkpoints += 1;
            match check_checkpoint(&session_id, e, &prev_hash) {
                Ok(pk) => {
                    report.signed_through = Some(e.seq.saturating_sub(1));
                    if !report.signers.contains(&pk) {
                        report.signers.push(pk);
                    }
                }
                Err(p) => report.problems.push(p),
            }
        }
        prev_hash = e.hash.clone();
    }
    report.head = Some(prev_hash);
    report
}

fn check_checkpoint(session_id: &str, e: &Entry, prev_hash: &str) -> Result<String, Problem> {
    let seq = e.seq;
    let body: CheckpointBody =
        serde_json::from_value(e.body.clone()).map_err(|_| Problem::MalformedCheckpoint { seq })?;
    if body.signed_head != prev_hash || body.signed_seq + 1 != seq {
        return Err(Problem::CheckpointHead { seq });
    }
    let pk: [u8; 32] = hex::decode(&body.public_key)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(Problem::MalformedCheckpoint { seq })?;
    let sig: [u8; 64] = hex::decode(&body.signature)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(Problem::MalformedCheckpoint { seq })?;
    let vk = VerifyingKey::from_bytes(&pk).map_err(|_| Problem::MalformedCheckpoint { seq })?;
    vk.verify(
        &signing_message(session_id, body.signed_seq, &body.signed_head),
        &Signature::from_bytes(&sig),
    )
    .map_err(|_| Problem::BadSignature { seq })?;
    Ok(body.public_key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> SigningKey {
        SigningKey::generate(&mut rand::rngs::OsRng)
    }

    fn sample(key: &SigningKey) -> Vec<Entry> {
        let mut w = ChainWriter::new("s-1");
        let mut v = vec![w.append(1, SESSION_KIND, json!({"session_id": "s-1"}))];
        v.push(w.append(2, "user", json!({"text": "hi"})));
        v.push(w.checkpoint(3, key).unwrap());
        v.push(w.append(4, "assistant", json!({"text": "hello"})));
        v
    }

    #[test]
    fn valid_chain() {
        let k = key();
        let r = verify(&sample(&k));
        assert!(r.is_valid(), "{:?}", r.problems);
        assert_eq!(r.checkpoints, 1);
        assert_eq!(r.signed_through, Some(1));
        assert_eq!(r.unsigned_tail(), 1);
        assert_eq!(r.signers, vec![hex::encode(k.verifying_key().as_bytes())]);
    }

    #[test]
    fn tampered_body_detected() {
        let mut v = sample(&key());
        v[1].body = json!({"text": "bye"});
        let r = verify(&v);
        assert_eq!(r.problems, vec![Problem::HashMismatch { seq: 1 }]);
    }

    #[test]
    fn rehashed_tamper_breaks_link_and_signature() {
        let mut v = sample(&key());
        v[1].body = json!({"text": "bye"});
        v[1].hash = v[1].compute_hash();
        let r = verify(&v);
        assert!(r.problems.contains(&Problem::BrokenLink { seq: 2 }));
        assert!(r.problems.contains(&Problem::CheckpointHead { seq: 2 }));
    }

    #[test]
    fn deleted_entry_detected() {
        let mut v = sample(&key());
        v.remove(1);
        assert!(!verify(&v).is_valid());
    }

    #[test]
    fn signature_bound_to_session() {
        let k = key();
        let mut w = ChainWriter::new("other");
        let mut v = vec![w.append(1, SESSION_KIND, json!({"session_id": "s-1"}))];
        v.push(w.checkpoint(2, &k).unwrap());
        assert_eq!(verify(&v).problems, vec![Problem::BadSignature { seq: 1 }]);
    }

    #[test]
    fn resume_continues_chain() {
        let k = key();
        let v = sample(&k);
        let mut w = ChainWriter::resume("s-1", &v);
        let mut v2 = v.clone();
        v2.push(w.append(5, "user", json!({"text": "more"})));
        v2.push(w.checkpoint(6, &k).unwrap());
        let r = verify(&v2);
        assert!(r.is_valid(), "{:?}", r.problems);
        assert_eq!(r.unsigned_tail(), 0);
    }
}
