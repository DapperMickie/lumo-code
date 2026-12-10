use std::path::Path;

use anyhow::Result;
use lumo_core::session::{SubagentCheck, SubagentStatus, verify_file};
use lumo_core::{FileStatus, ParentStatus};
use serde_json::{Value, json};

fn short(s: &str) -> &str {
    &s[..s.len().min(12)]
}

/// Print a verification report. Returns whether the trace is intact.
pub fn run(path: &Path, root: &Path, as_json: bool) -> Result<bool> {
    let out = verify_file(path, Some(root))?;
    let r = &out.report;
    let header = out.header.clone().unwrap_or(Value::Null);
    let field = |k: &str| {
        header
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string()
    };

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "valid": r.is_valid(),
                "session_id": r.session_id,
                "entries": r.entries,
                "head": r.head,
                "checkpoints": r.checkpoints,
                "signed_through": r.signed_through,
                "unsigned_tail": r.unsigned_tail(),
                "signers": r.signers,
                "problems": r.problems.iter().map(ToString::to_string).collect::<Vec<_>>(),
                "parent": out.parent.as_ref().map(|p| json!({
                    "session_id": p.session_id,
                    "seq": p.seq,
                    "status": match &p.status {
                        ParentStatus::Verified => "verified".to_string(),
                        ParentStatus::Missing => "missing".to_string(),
                        ParentStatus::Mismatch(m) => format!("mismatch: {m}"),
                    },
                })),
                "tool_calls": out.tool_calls,
                "approvals": out.approvals,
                "subagents": out.subagents.iter().map(|s| json!({
                    "session_id": s.session_id,
                    "status": match &s.status {
                        SubagentStatus::Verified => "verified".to_string(),
                        SubagentStatus::Missing => "missing".to_string(),
                        SubagentStatus::Mismatch(m) => format!("mismatch: {m}"),
                    },
                })).collect::<Vec<_>>(),
                "files": out.files.iter().map(|f| json!({
                    "path": f.path,
                    "status": match f.status { FileStatus::Matches => "matches", FileStatus::Modified => "modified", FileStatus::Missing => "missing" },
                })).collect::<Vec<_>>(),
            }))?
        );
        return Ok(r.is_valid() && parent_ok(&out.parent) && subagents_ok(&out.subagents));
    }

    println!(
        "Session {} · {} · model {}",
        r.session_id.as_deref().unwrap_or("?"),
        field("agent"),
        field("model")
    );
    println!("  {}", path.display());
    if r.is_valid() {
        println!(
            "  ✓ hash chain intact: {} entries, head {}",
            r.entries,
            short(r.head.as_deref().unwrap_or(""))
        );
    } else {
        println!("  ✗ hash chain broken:");
        for p in &r.problems {
            println!("      {p}");
        }
    }
    match r.signed_through {
        Some(_) if !r.is_valid() => {
            println!(
                "  ✗ the signatures cover the original hashes, which the edited entries no longer match"
            );
        }
        Some(s) => {
            let signers: Vec<&str> = r.signers.iter().map(|k| short(k)).collect();
            let device = field("device_key");
            let who = if r.signers == [device] {
                "this session's device key"
            } else {
                "key"
            };
            println!(
                "  ✓ signed by {who} {} through entry {s} ({} checkpoint{})",
                signers.join(", "),
                r.checkpoints,
                if r.checkpoints == 1 { "" } else { "s" }
            );
            if r.unsigned_tail() > 0 {
                println!(
                    "  ! {} entries after the last signature (session still running or crashed)",
                    r.unsigned_tail()
                );
            }
        }
        None => println!("  ! no signed checkpoints"),
    }
    if let Some(p) = &out.parent {
        let id = &p.session_id[..p.session_id.len().min(8)];
        match &p.status {
            ParentStatus::Verified => {
                println!(
                    "  ✓ branched from {id} at entry {}: link and replayed history match",
                    p.seq
                )
            }
            ParentStatus::Missing => println!(
                "  ! branched from {id} at entry {}, but that session isn't on this device",
                p.seq
            ),
            ParentStatus::Mismatch(m) => println!("  ✗ branched from {id} at entry {}: {m}", p.seq),
        }
    }
    let approvals: Vec<String> = out
        .approvals
        .iter()
        .map(|(k, v)| format!("{v} {k}"))
        .collect();
    println!(
        "  · {} tool call{}{}",
        out.tool_calls,
        if out.tool_calls == 1 { "" } else { "s" },
        if approvals.is_empty() {
            String::new()
        } else {
            format!(", approvals: {}", approvals.join(", "))
        }
    );
    if !out.subagents.is_empty() {
        let ok = (out.subagents.iter())
            .filter(|s| s.status == SubagentStatus::Verified)
            .count();
        let n = out.subagents.len();
        if ok == n {
            println!(
                "  ✓ {n} subagent session{} intact and linked",
                if n == 1 { "" } else { "s" }
            );
        }
        for s in &out.subagents {
            let id = &s.session_id[..s.session_id.len().min(8)];
            match &s.status {
                SubagentStatus::Verified => {}
                SubagentStatus::Missing => {
                    println!("  ! subagent session {id} isn't on this device")
                }
                SubagentStatus::Mismatch(m) => println!("  ✗ subagent session {id}: {m}"),
            }
        }
    }
    if !out.files.is_empty() {
        println!("  Files the agent wrote, compared with the working tree:");
        for f in &out.files {
            let (mark, label) = match f.status {
                FileStatus::Matches => ("✓", "matches the agent's last write"),
                FileStatus::Modified => ("~", "changed since"),
                FileStatus::Missing => ("?", "missing"),
            };
            println!("    {mark} {}  {label}", f.path);
        }
    }
    Ok(r.is_valid() && parent_ok(&out.parent) && subagents_ok(&out.subagents))
}

fn parent_ok(p: &Option<lumo_core::ParentCheck>) -> bool {
    !matches!(p, Some(p) if matches!(p.status, ParentStatus::Mismatch(_)))
}

fn subagents_ok(s: &[SubagentCheck]) -> bool {
    !s.iter()
        .any(|s| matches!(s.status, SubagentStatus::Mismatch(_)))
}
