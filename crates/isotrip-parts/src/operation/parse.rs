// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Flat part indices and physical ranges into the original octets.
use super::{
    Document, Error, Header, Limits, MediaType, Part, Problem, ProblemKind, Rules, Structure,
    StructureKind, TransferEncoding, transfer,
};
use std::{borrow::Cow, ops::Range};

#[derive(Clone, Copy)]
struct Line {
    start: usize,
    content_end: usize,
    end: usize,
}

fn line(source: &[u8], start: usize, end: usize) -> Line {
    let next = purrdf_lex::scan::find_byte(&source[start..end], b'\n');
    let end = next.map_or(end, |offset| start + offset + 1);
    let mut content_end = end;
    if source.get(content_end.wrapping_sub(1)) == Some(&b'\n') {
        content_end -= 1;
        if content_end > start && source[content_end - 1] == b'\r' {
            content_end -= 1;
        }
    }
    Line {
        start,
        content_end,
        end,
    }
}

#[derive(Clone, Copy)]
enum DefaultType {
    Text,
    Message,
}

type Child = (Range<usize>, DefaultType);

struct Job {
    range: Range<usize>,
    parent: Option<usize>,
    ordinal: usize,
    depth: usize,
    default_type: DefaultType,
}

pub(crate) fn scan<'a>(
    source: &'a [u8],
    limits: Limits,
    rules: &mut impl Rules,
) -> Result<Document<'a>, Error> {
    Limits::check(limits.source_bytes, source.len() as u64, "source bytes")?;
    Limits::check(limits.parts, 1, "parts")?;
    rules.enter(source.len())?;
    let mut start = 0;
    while start < source.len() {
        let physical = line(source, start, source.len());
        Limits::check(
            limits.line_bytes,
            (physical.content_end - start) as u64,
            "line bytes",
        )?;
        rules.line(start..physical.end)?;
        start = physical.end;
    }
    let mut document = Document {
        source,
        parts: Vec::new(),
        headers: Vec::new(),
        framing: Vec::new(),
        problems: Vec::new(),
    };
    let mut jobs = vec![Job {
        range: 0..source.len(),
        parent: None,
        ordinal: 0,
        depth: 0,
        default_type: DefaultType::Text,
    }];
    while let Some(job) = jobs.pop() {
        Limits::check(limits.parts, document.parts.len() as u64 + 1, "parts")?;
        if job.parent.is_some() {
            rules.enter(job.range.len())?;
        }
        let index = document.parts.len();
        let (headers, body) = parse_headers(&mut document, index, job.range.clone(), limits)?;
        let media_type = declared_type(&mut document, index, &headers, job.default_type);
        let encoding = declared_encoding(&mut document, index, &headers, rules)?;
        let part = Part {
            parent: job.parent,
            ordinal: job.ordinal,
            depth: job.depth,
            span: job.range,
            body,
            headers,
            children: Vec::new(),
            media_type,
            transfer_encoding: encoding,
        };
        document.parts.push(part);
        if let Some(parent) = job.parent {
            document.parts[parent].children.push(index);
        }
        let children = child_ranges(&mut document, index, rules)?;
        for (ordinal, (range, default_type)) in children.into_iter().enumerate().rev() {
            jobs.push(Job {
                range,
                parent: Some(index),
                ordinal,
                depth: job.depth + 1,
                default_type,
            });
        }
    }
    Ok(document)
}

fn problem(problems: &mut Vec<Problem>, part: usize, span: Range<usize>, kind: ProblemKind) {
    problems.push(Problem { part, span, kind });
}

#[expect(
    clippy::too_many_lines,
    reason = "Keep the grammar transitions together with their shared cursor and error positions."
)]
fn parse_headers(
    document: &mut Document<'_>,
    part: usize,
    range: Range<usize>,
    limits: Limits,
) -> Result<(Vec<usize>, Range<usize>), Error> {
    let source = document.source;
    let mut headers: Vec<usize> = Vec::new();
    let mut at = range.start;
    while at < range.end {
        let physical = line(source, at, range.end);
        if physical.end - physical.content_end == 1 && source[physical.content_end] == b'\n' {
            problem(
                &mut document.problems,
                part,
                physical.content_end..physical.end,
                ProblemKind::BareLf,
            );
        }
        if physical.content_end == at {
            return Ok((headers, physical.end..range.end));
        }
        let payload = &source[at..physical.content_end];
        for (offset, byte) in payload.iter().enumerate() {
            if *byte == b'\r' {
                problem(
                    &mut document.problems,
                    part,
                    at + offset..at + offset + 1,
                    ProblemKind::BareCr,
                );
            }
        }
        if payload.iter().any(|byte| *byte >= 128) {
            problem(
                &mut document.problems,
                part,
                at..physical.content_end,
                ProblemKind::NonAsciiHeader,
            );
        }
        if matches!(payload.first(), Some(b' ' | b'\t')) {
            if let Some(previous) = headers
                .last()
                .copied()
                .filter(|previous| document.headers[*previous].name.is_some())
            {
                let header = &mut document.headers[previous];
                header.span.end = physical.end;
                header.segments.push(at..physical.content_end);
                at = physical.end;
                continue;
            }
            problem(
                &mut document.problems,
                part,
                at..physical.end,
                ProblemKind::OrphanFold,
            );
        }
        Limits::check(limits.headers, document.headers.len() as u64 + 1, "headers")?;
        let colon = purrdf_lex::scan::find_byte(payload, b':');
        let name = colon
            .filter(|length| {
                *length > 0
                    && payload[..*length]
                        .iter()
                        .all(|byte| (33..=126).contains(byte) && *byte != b':')
            })
            .map(|length| at..at + length);
        if name.is_none() {
            problem(
                &mut document.problems,
                part,
                at..physical.end,
                ProblemKind::InvalidHeader,
            );
        }
        let value_start = name.as_ref().map_or(at, |name| name.end + 1);
        let index = document.headers.len();
        document.headers.push(Header {
            part,
            ordinal: headers.len(),
            span: at..physical.end,
            name,
            segments: std::iter::once(value_start..physical.content_end).collect(),
        });
        headers.push(index);
        at = physical.end;
    }
    problem(
        &mut document.problems,
        part,
        range.end..range.end,
        ProblemKind::MissingHeaderSeparator,
    );
    Ok((headers, range.end..range.end))
}

fn header_values<'a>(
    document: &Document<'a>,
    headers: &[usize],
    name: &[u8],
) -> Vec<(Range<usize>, Cow<'a, [u8]>)> {
    headers
        .iter()
        .filter_map(|index| {
            let header = &document.headers[*index];
            header
                .named(document.source, name)
                .then(|| (header.span.clone(), header.value(document.source)))
        })
        .collect()
}

#[expect(
    clippy::expect_used,
    clippy::unwrap_in_result,
    reason = "Invariant: nonempty declarations."
)]
fn declared_type(
    document: &mut Document<'_>,
    part: usize,
    headers: &[usize],
    default_type: DefaultType,
) -> Option<MediaType> {
    let values = header_values(document, headers, b"content-type");
    if values.is_empty() {
        return Some(match default_type {
            DefaultType::Text => MediaType {
                main: b"text".to_vec(),
                sub: b"plain".to_vec(),
                parameters: Vec::new(),
            },
            DefaultType::Message => MediaType {
                main: b"message".to_vec(),
                sub: b"rfc822".to_vec(),
                parameters: Vec::new(),
            },
        });
    }
    let mut parsed = None;
    let mut conflict = false;
    for (span, value) in &values {
        let current = parse_media_type(value);
        if current.is_none() {
            problem(
                &mut document.problems,
                part,
                span.clone(),
                ProblemKind::InvalidContentType,
            );
        }
        if let Some(previous) = &parsed {
            if *previous != current {
                conflict = true;
            }
        } else {
            parsed = Some(current);
        }
    }
    if values.len() > 1 {
        let extent = values[0].0.start..values.last().expect("nonempty declarations").0.end;
        problem(
            &mut document.problems,
            part,
            extent.clone(),
            ProblemKind::DuplicateStructuralHeader,
        );
        if conflict {
            problem(
                &mut document.problems,
                part,
                extent,
                ProblemKind::ConflictingStructuralHeaders,
            );
            return None;
        }
    }
    parsed.flatten()
}

/// The one token of a transfer declaration in its original case. A malformed
/// declaration has none.
pub(crate) fn transfer_token(bytes: &[u8]) -> Option<&[u8]> {
    let mut parser = FieldParser { bytes, at: 0 };
    parser.token().filter(|_| parser.done())
}

#[expect(clippy::expect_used, reason = "Invariant: nonempty declarations.")]
fn declared_encoding(
    document: &mut Document<'_>,
    part: usize,
    headers: &[usize],
    rules: &impl Rules,
) -> Result<TransferEncoding, Error> {
    let values = header_values(document, headers, b"content-transfer-encoding");
    let mut encoding = None;
    let mut conflict = false;
    for (span, value) in &values {
        let current = if let Some(operation) = rules.declared(transfer_token(value))? {
            operation
        } else {
            problem(
                &mut document.problems,
                part,
                span.clone(),
                ProblemKind::InvalidTransferEncoding,
            );
            TransferEncoding::Unknown(value.to_vec())
        };
        if let Some(previous) = &encoding {
            if *previous != current {
                conflict = true;
            }
        } else {
            encoding = Some(current);
        }
    }
    if values.len() > 1 {
        let extent = values[0].0.start..values.last().expect("nonempty declarations").0.end;
        problem(
            &mut document.problems,
            part,
            extent.clone(),
            ProblemKind::DuplicateStructuralHeader,
        );
        if conflict {
            problem(
                &mut document.problems,
                part,
                extent,
                ProblemKind::ConflictingStructuralHeaders,
            );
            return Ok(TransferEncoding::Ambiguous);
        }
    }
    encoding.map_or_else(|| rules.implicit(), Ok)
}

#[expect(clippy::expect_used, reason = "Invariant: multipart type is present.")]
#[expect(
    clippy::too_many_lines,
    reason = "Keep the grammar transitions together with their shared cursor and error positions."
)]
fn child_ranges(
    document: &mut Document<'_>,
    part: usize,
    rules: &mut impl Rules,
) -> Result<Vec<Child>, Error> {
    let source = document.source;
    let entry = &document.parts[part];
    let problems = &mut document.problems;
    let media = entry.media_type.as_ref();
    let body = entry.body.clone();
    let encoding = &entry.transfer_encoding;
    // Header encoded words are validated after all continuations have arrived.
    for &index in &entry.headers {
        let header = &document.headers[index];
        let name = header.name.as_ref().map(|range| &source[range.clone()]);
        let words = transfer::encoded_words_valid(&header.value(source), name);
        let long_word_line = words == Ok(true)
            && header
                .raw(source)
                .split(|byte| *byte == b'\n')
                .any(|line| line.strip_suffix(b"\r").unwrap_or(line).len() > 76);
        if words.is_err() || long_word_line {
            problem(
                problems,
                part,
                header.span.clone(),
                ProblemKind::InvalidEncodedWord,
            );
        }
    }
    let multipart = media.is_some_and(|value| value.main == b"multipart");
    let message = media.is_some_and(|value| value.main == b"message" && value.sub == b"rfc822");
    let mut decoded = 0;
    let valid = transfer::visit(&source[body.clone()], encoding, |bytes| {
        decoded += bytes.len();
    })
    .is_ok();
    rules.decoded(decoded)?;
    if matches!(
        encoding,
        TransferEncoding::SevenBit | TransferEncoding::EightBit
    ) {
        let bytes = &source[body.clone()];
        if !valid {
            problem(
                problems,
                part,
                body.clone(),
                ProblemKind::InvalidTransferEncoding,
            );
        }
        for (offset, byte) in bytes.iter().enumerate() {
            let kind = match *byte {
                b'\n' if offset == 0 || bytes[offset - 1] != b'\r' => Some(ProblemKind::BareLf),
                b'\r' if bytes.get(offset + 1) != Some(&b'\n') => Some(ProblemKind::BareCr),
                _ => None,
            };
            if let Some(kind) = kind {
                problem(
                    problems,
                    part,
                    body.start + offset..body.start + offset + 1,
                    kind,
                );
            }
        }
    }
    if multipart || message {
        if !matches!(
            encoding,
            TransferEncoding::SevenBit | TransferEncoding::EightBit | TransferEncoding::Binary
        ) {
            problem(
                problems,
                part,
                body,
                ProblemKind::UnsupportedContainerEncoding,
            );
            return Ok(Vec::new());
        }
    } else if !matches!(
        encoding,
        TransferEncoding::SevenBit | TransferEncoding::EightBit
    ) && !valid
    {
        problem(
            problems,
            part,
            body.clone(),
            ProblemKind::InvalidTransferEncoding,
        );
    }
    if message {
        rules.child(entry.depth + 1)?;
        return Ok(vec![(body, DefaultType::Text)]);
    }
    if !multipart {
        return Ok(Vec::new());
    }
    let media = media.expect("multipart type is present");
    let mut boundaries = media
        .parameters
        .iter()
        .filter(|(name, _)| name == b"boundary");
    let Some((_, boundary)) = boundaries.next() else {
        problem(problems, part, body, ProblemKind::MissingBoundary);
        return Ok(Vec::new());
    };
    // RFC2046 §5.1.1's 1..70 bchars syntax is a typed syntax observation,
    // never a resource ceiling or a reason to discard the original cover.
    if boundary.is_empty()
        || boundary.len() > 70
        || boundary.last() == Some(&b' ')
        || boundary.iter().any(|byte| {
            !byte.is_ascii_alphanumeric()
                && !matches!(
                    byte,
                    b'\''
                        | b'('
                        | b')'
                        | b'+'
                        | b'_'
                        | b','
                        | b'-'
                        | b'.'
                        | b'/'
                        | b':'
                        | b'='
                        | b'?'
                        | b' '
                )
        })
        || boundaries.any(|(_, other)| other != boundary)
    {
        problem(problems, part, body, ProblemKind::InvalidContentType);
        return Ok(Vec::new());
    }
    let default_type = if media.sub == b"digest" {
        DefaultType::Message
    } else {
        DefaultType::Text
    };
    multipart_children(
        source,
        part,
        entry,
        (boundary, default_type),
        problems,
        &mut document.framing,
        rules,
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Keep the grammar transitions together with their shared cursor and error positions."
)]
fn multipart_children(
    source: &[u8],
    part: usize,
    entry: &Part,
    (boundary, default_type): (&[u8], DefaultType),
    problems: &mut Vec<Problem>,
    framing: &mut Vec<Structure>,
    rules: &mut impl Rules,
) -> Result<Vec<Child>, Error> {
    let body = entry.body.clone();
    let binary = entry.transfer_encoding == TransferEncoding::Binary;
    let mut children = Vec::new();
    let mut at = body.start;
    let mut open: Option<usize> = None;
    let mut found = false;
    while at < body.end {
        let physical = line(source, at, body.end);
        let payload = &source[at..physical.content_end];
        let marker = payload
            .strip_prefix(b"--")
            .and_then(|tail| tail.strip_prefix(boundary));
        let closing = marker.and_then(|tail| tail.strip_prefix(b"--"));
        let recognized = marker
            .is_some_and(|tail| tail.iter().all(|byte| matches!(byte, b' ' | b'\t')))
            || closing.is_some_and(|tail| tail.iter().all(|byte| matches!(byte, b' ' | b'\t')));
        if recognized {
            if binary
                && physical.end - physical.content_end == 1
                && source[physical.content_end] == b'\n'
            {
                problem(
                    problems,
                    part,
                    physical.content_end..physical.end,
                    ProblemKind::BareLf,
                );
            }
            if closing.is_some() && !found {
                problem(
                    problems,
                    part,
                    physical.start..physical.end,
                    ProblemKind::MissingOpeningBoundary,
                );
            }
            let mut boundary_start = physical.start;
            if boundary_start >= body.start + 2
                && &source[boundary_start - 2..boundary_start] == b"\r\n"
            {
                boundary_start -= 2;
            } else if boundary_start > body.start && source[boundary_start - 1] == b'\n' {
                boundary_start -= 1;
                if binary {
                    problem(
                        problems,
                        part,
                        boundary_start..physical.start,
                        ProblemKind::BareLf,
                    );
                }
            }
            // Adjacent delimiter lines do not invent a backwards empty child
            // by charging the previous delimiter's own ending to this one.
            boundary_start = boundary_start.max(open.unwrap_or(body.start));
            if let Some(start) = open.take() {
                // The parent owns the delimiter CRLF, not the preceding child.
                children.push((start..boundary_start, default_type));
            } else if !found {
                framing.push(Structure {
                    part,
                    span: body.start..boundary_start,
                    kind: StructureKind::Preamble,
                });
            }
            found = true;
            let kind = if closing.is_some() {
                StructureKind::ClosingBoundary
            } else {
                StructureKind::Boundary
            };
            framing.push(Structure {
                part,
                span: boundary_start..physical.end,
                kind,
            });
            if closing.is_some() {
                framing.push(Structure {
                    part,
                    span: physical.end..body.end,
                    kind: StructureKind::Epilogue,
                });
                return Ok(children);
            }
            rules.child(entry.depth + 1)?;
            open = Some(physical.end);
        } else if marker.is_some() {
            problem(
                problems,
                part,
                physical.start..physical.end,
                ProblemKind::UnexpectedBoundary,
            );
        }
        at = physical.end;
    }
    if let Some(start) = open {
        children.push((start..body.end, default_type));
    }
    problem(
        problems,
        part,
        body.clone(),
        if found {
            ProblemKind::MissingClosingBoundary
        } else {
            ProblemKind::MissingBoundary
        },
    );
    if !found {
        framing.push(Structure {
            part,
            span: body,
            kind: StructureKind::Preamble,
        });
    }
    Ok(children)
}

struct FieldParser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> FieldParser<'a> {
    fn cfws(&mut self) -> bool {
        loop {
            while self
                .bytes
                .get(self.at)
                .is_some_and(|byte| matches!(byte, b' ' | b'\t'))
            {
                self.at += 1;
            }
            if self.bytes.get(self.at) != Some(&b'(') {
                return true;
            }
            self.at += 1;
            let mut depth = 1usize;
            while depth > 0 {
                let Some(byte) = self.bytes.get(self.at).copied() else {
                    return false;
                };
                self.at += 1;
                match byte {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    b'\\' => {
                        if self.at == self.bytes.len() {
                            return false;
                        }
                        self.at += 1;
                    }
                    b'\r' | b'\n' => return false,
                    _ => {}
                }
            }
        }
    }

    fn token(&mut self) -> Option<&'a [u8]> {
        if !self.cfws() {
            return None;
        }
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(|byte| {
            byte.is_ascii_graphic()
                && !matches!(
                    byte,
                    b'(' | b')'
                        | b'<'
                        | b'>'
                        | b'@'
                        | b','
                        | b';'
                        | b':'
                        | b'\\'
                        | b'"'
                        | b'/'
                        | b'['
                        | b']'
                        | b'?'
                        | b'='
                )
        }) {
            self.at += 1;
        }
        (self.at > start).then_some(&self.bytes[start..self.at])
    }

    fn expect(&mut self, byte: u8) -> bool {
        if !self.cfws() || self.bytes.get(self.at) != Some(&byte) {
            return false;
        }
        self.at += 1;
        true
    }

    fn value(&mut self) -> Option<Vec<u8>> {
        if !self.cfws() {
            return None;
        }
        if self.bytes.get(self.at) != Some(&b'"') {
            return self.token().map(<[u8]>::to_vec);
        }
        self.at += 1;
        let mut value = Vec::new();
        loop {
            let mut byte = *self.bytes.get(self.at)?;
            self.at += 1;
            match byte {
                b'"' => return Some(value),
                b'\\' => {
                    byte = *self.bytes.get(self.at)?;
                    self.at += 1;
                }
                b'\r' | b'\n' => return None,
                _ => {}
            }
            value.push(byte);
        }
    }

    fn done(&mut self) -> bool {
        self.cfws() && self.at == self.bytes.len()
    }
}

fn parse_media_type(bytes: &[u8]) -> Option<MediaType> {
    let mut parser = FieldParser { bytes, at: 0 };
    let main = parser.token()?.to_ascii_lowercase();
    if !parser.expect(b'/') {
        return None;
    }
    let sub = parser.token()?.to_ascii_lowercase();
    let mut parameters = Vec::new();
    while !parser.done() {
        if !parser.expect(b';') {
            return None;
        }
        let name = parser.token()?.to_ascii_lowercase();
        if !parser.expect(b'=') {
            return None;
        }
        let value = parser.value()?;
        parameters.push((name, value));
    }
    Some(MediaType {
        main,
        sub,
        parameters,
    })
}
