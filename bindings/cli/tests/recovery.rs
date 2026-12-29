// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A transcode is recovered by a later process that holds only the delivered
//! fields and the local registrations. The recovery refuses an altered primary
//! and a swapped witness with no source in the reply.

mod support;

use std::{fmt::Write as _, fs, io, process::Command};
use support::Scratch;

const CSV: &[u8] = include_bytes!("../../../reference/isotrip-0.3/examples/input.csv");

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // A string takes every write.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn unhex(text: &str) -> io::Result<Vec<u8>> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).map_err(io::Error::other))
        .collect()
}

/// A field that the reply must hold.
fn field<'a>(reply: &'a str, key: &str) -> io::Result<&'a str> {
    top_level(reply, key).ok_or_else(|| io::Error::other(format!("no {key} in {reply}")))
}

/// The value of a top-level field of a reply. A string value is its text,
/// which holds no escapes here, and an object value is its balanced text. A
/// nested key with the same name is not a match.
fn top_level<'a>(reply: &'a str, key: &str) -> Option<&'a str> {
    let bytes = reply.as_bytes();
    let (mut depth, mut in_string, mut escaped) = (0_usize, false, false);
    let mut start = 0;
    for (at, &byte) in bytes.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
                // A string that ends at depth one and names the key is a key.
                if depth == 1 && &reply[start + 1..at] == key && bytes.get(at + 1) == Some(&b':') {
                    return value_at(reply, at + 2);
                }
            }
            continue;
        }
        match byte {
            b'"' => {
                in_string = true;
                start = at;
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The string or balanced object that starts at `at`.
fn value_at(reply: &str, at: usize) -> Option<&str> {
    let bytes = reply.as_bytes();
    match bytes.get(at)? {
        b'"' => {
            let end = reply[at + 1..].find('"')? + at + 1;
            Some(&reply[at + 1..end])
        }
        b'{' => {
            let mut depth = 0_usize;
            for (offset, byte) in bytes[at..].iter().enumerate() {
                match byte {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(&reply[at..=at + offset]);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        _ => None,
    }
}

/// Run the shipped command on `command` and return the reply text.
fn run(scratch: &Scratch, command: &str, reply: &str) -> io::Result<String> {
    fs::write(scratch.path.join(format!("{reply}.command")), command)?;
    let run = Command::new(env!("CARGO_BIN_EXE_isotrip"))
        .args([format!("{reply}.command"), reply.to_owned()])
        .current_dir(&scratch.path)
        .output()?;
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    fs::read_to_string(scratch.path.join(reply))
}

/// The transcode of the CSV source under `csv.gz.gz`, as its delivered fields.
fn delivered(scratch: &Scratch, source: &[u8], name: &str) -> io::Result<String> {
    let command = format!(
        r#"{{"op":"transcode","from":"csv","to":"csv.gz.gz+archive","source":"{}"}}"#,
        hex(source)
    );
    run(scratch, &command, name)
}

fn recovery(reply: &str, primary: &str, witness: &str) -> io::Result<String> {
    let report = field(reply, "report")?;
    let mut command = format!(
        r#"{{"op":"recover_transcode","from":"csv","to":"csv.gz.gz+archive","primary":"{primary}","witness":"{witness}","report":"{report}""#
    );
    if let Some(reader) = top_level(reply, "documentReader") {
        command.push_str(r#","documentReader":"#);
        command.push_str(reader);
    }
    command.push('}');
    Ok(command)
}

#[test]
fn a_later_process_recovers_the_transcode_and_refuses_altered_evidence() -> io::Result<()> {
    let scratch = Scratch::new("recovery")?;
    let made = delivered(&scratch, CSV, "made.json")?;
    assert_eq!(top_level(&made, "status"), Some("converted"), "{made}");
    let primary = field(&made, "primary")?;
    let witness = field(&made, "witness")?;

    let recovered = run(
        &scratch,
        &recovery(&made, primary, witness)?,
        "recovered.json",
    )?;
    assert_eq!(
        top_level(&recovered, "status"),
        Some("recovered"),
        "{recovered}"
    );
    assert_eq!(unhex(field(&recovered, "source")?)?, CSV);

    // An altered primary and a swapped witness refuse with no source.
    let flipped = if &primary[2..3] == "0" { "1" } else { "0" };
    let altered = format!("{}{flipped}{}", &primary[..2], &primary[3..]);
    let refused = run(
        &scratch,
        &recovery(&made, &altered, witness)?,
        "altered.json",
    )?;
    assert_eq!(top_level(&refused, "status"), Some("error"), "{refused}");
    assert!(refused.contains("E_EVIDENCE"), "{refused}");
    assert!(top_level(&refused, "source").is_none(), "{refused}");

    let other = delivered(&scratch, b"x,y\r\n1,2\r\n", "other.json")?;
    let other_witness = field(&other, "witness")?;
    let swapped = run(
        &scratch,
        &recovery(&made, primary, other_witness)?,
        "swapped.json",
    )?;
    assert_eq!(top_level(&swapped, "status"), Some("error"), "{swapped}");
    assert!(swapped.contains("E_EVIDENCE"), "{swapped}");
    assert!(top_level(&swapped, "source").is_none(), "{swapped}");
    // Every refusal publishes its reply and no temporary name.
    assert!(
        scratch
            .names()?
            .iter()
            .all(|name| !name.starts_with(".isotrip-")),
        "a temporary name remains"
    );
    Ok(())
}
