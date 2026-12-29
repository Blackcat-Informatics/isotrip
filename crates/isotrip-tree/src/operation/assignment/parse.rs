// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! [TOML 1.1 grammar](https://toml.io/en/v1.1.0), with explicit container frames.
//! Table declaration identity is resolved against arena parents, never a flattened
//! dotted string: quoted dots and distinct array elements cannot alias.

use super::{
    Bounds, Error, Float, Integers, Key, Kind, Location, Node, Scalar, Statement, TableOrigin, cost,
};
use purrdf_lex::allocation::{Admission, Memory, Resident, StorageError};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::num::ParseIntError;
use std::ops::Range;

/// The nodes, statements and key tokens that one parse retains.
pub type Parsed = (Vec<Node>, Vec<Statement>, Vec<Key>);

/// Which authored occurrences the parser returns. Both modes apply the same
/// charges and limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retain {
    /// Nodes, statements and key tokens.
    Source,
    /// Nodes alone; the statement and key lists are empty.
    Nodes,
}

/// Parse one TOML 1.1 document into the flat arena of its nodes.
///
/// Returns the source text, which borrows `input`, and the retained
/// occurrences chosen by `retain`. `integers` states the admitted integers.
///
/// # Errors
/// Returns [`Error::Limit`] when the source or its model exceeds `bounds`,
/// [`Error::Utf8`] for invalid UTF-8, [`Error::Syntax`] for a grammar or
/// table-definition conflict or a decimal literal that overflows `f64`,
/// [`Error::IntegerRange`] for an integer outside `integers`,
/// and [`Error::Storage`] when admission refuses the retained model.
pub fn parse_bytes(
    input: &[u8],
    bounds: Bounds,
    integers: Integers,
    retain: Retain,
) -> Result<(&str, Parsed), Error> {
    if input.len() as u64 > bounds.max_source_bytes {
        return Err(Error::Limit {
            location: Location {
                byte: 0,
                line: 1,
                column: 1,
            },
            resource: "source bytes",
            limit: bounds.max_source_bytes,
        });
    }
    let text = std::str::from_utf8(input).map_err(|error| Error::Utf8 {
        at: error.valid_up_to(),
    })?;
    Ok((text, parse(text, bounds, integers, retain)?))
}

fn parse(text: &str, bounds: Bounds, integers: Integers, retain: Retain) -> Result<Parsed, Error> {
    let mut reader = Reader {
        text,
        at: 0,
        bounds,
        integers,
        retain,
        nodes: Vec::new(),
        statements: Vec::new(),
        keys: Vec::new(),
        names: BTreeMap::new(),
        retained: 0,
    };
    reader.add(None, None, Kind::Table(TableOrigin::Root), 0..text.len())?;
    let mut current = 0;
    let mut statements = 0_u64;
    loop {
        reader.space(true)?;
        if reader.peek().is_none() {
            return Ok((reader.nodes, reader.statements, reader.keys));
        }
        let start = reader.at;
        let (keys, node, header) = if reader.peek() == Some(b'[') {
            reader.at += 1;
            let array = reader.eat(b'[');
            let keys = reader.keys()?;
            reader.expect(b']')?;
            if array {
                reader.expect(b']')?;
            }
            let node = reader.header(&keys, array, start..reader.at)?;
            current = node;
            (keys, node, true)
        } else {
            let keys = reader.keys()?;
            reader.expect(b'=')?;
            reader.horizontal();
            let (parent, key) = reader.assignment(current, &keys)?;
            let node = reader.value(parent, Some(key))?;
            (keys, node, false)
        };
        reader.charge(cost::statement(
            keys.len(),
            keys.iter().map(|k| k.decoded.len()).sum(),
        ))?;
        if statements >= u64::from(bounds.max_nodes) {
            return reader.limit("statements", u64::from(bounds.max_nodes));
        }
        statements += 1;
        if retain == Retain::Source {
            reader.statements.push(Statement {
                span: start..reader.at,
                keys,
                node,
                header,
            });
        }
        reader.horizontal();
        if reader.peek() == Some(b'#') {
            reader.comment()?;
        }
        if reader.peek().is_some() {
            reader.newline()?;
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    bounds: Bounds,
    integers: Integers,
    retain: Retain,
    nodes: Vec<Node>,
    statements: Vec<Statement>,
    keys: Vec<Key>,
    names: BTreeMap<(usize, Cow<'a, str>), usize>,
    retained: u64,
}

impl<'a> Reader<'a> {
    #[expect(
        clippy::string_slice,
        reason = "The cursor advances by complete scalars or ASCII punctuation."
    )]
    fn location(&self) -> Location {
        let prefix = &self.text[..self.at];
        Location {
            byte: self.at,
            line: prefix.bytes().filter(|&b| b == b'\n').count() + 1,
            column: prefix
                .rsplit('\n')
                .next()
                .map_or(1, |line| line.chars().count() + 1),
        }
    }
    fn fail<T>(&self, expected: &'static str) -> Result<T, Error> {
        Err(Error::Syntax {
            location: self.location(),
            expected,
        })
    }
    fn limit<T>(&self, resource: &'static str, limit: u64) -> Result<T, Error> {
        Err(Error::Limit {
            location: self.location(),
            resource,
            limit,
        })
    }
    fn charge(&mut self, bytes: u64) -> Result<(), Error> {
        self.retained = self
            .retained
            .checked_add(bytes)
            .ok_or_else(|| Error::Limit {
                location: self.location(),
                resource: "model bytes",
                limit: self.bounds.max_model_bytes,
            })?;
        if self.retained > self.bounds.max_model_bytes {
            return self.limit("model bytes", self.bounds.max_model_bytes);
        }
        Ok(())
    }
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }
    fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, byte: u8) -> Result<(), Error> {
        if self.eat(byte) {
            Ok(())
        } else {
            self.fail("required TOML delimiter")
        }
    }
    fn horizontal(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.at += 1;
        }
    }
    fn newline(&mut self) -> Result<(), Error> {
        if self.eat(b'\n') || (self.eat(b'\r') && self.eat(b'\n')) {
            Ok(())
        } else {
            self.fail("LF or CRLF after a statement")
        }
    }
    fn comment(&mut self) -> Result<(), Error> {
        while let Some(byte) = self.peek() {
            if byte == b'\n'
                || (byte == b'\r' && self.text.as_bytes().get(self.at + 1) == Some(&b'\n'))
            {
                break;
            }
            if byte < 0x20 && byte != b'\t' || byte == 0x7f {
                return self.fail("no control characters in comments");
            }
            // Every stop is an ASCII byte or the end, so it is a scalar boundary.
            self.at += 1;
        }
        Ok(())
    }
    fn space(&mut self, multiline: bool) -> Result<(), Error> {
        loop {
            self.horizontal();
            if !multiline {
                return Ok(());
            }
            match self.peek() {
                Some(b'#') => self.comment()?,
                Some(b'\n' | b'\r') => self.newline()?,
                _ => return Ok(()),
            }
        }
    }
    #[expect(
        clippy::string_slice,
        reason = "The cursor advances by complete scalars or ASCII punctuation."
    )]
    fn keys(&mut self) -> Result<Vec<Key>, Error> {
        let mut keys = Vec::new();
        loop {
            self.horizontal();
            let start = self.at;
            let decoded = if let Some(b'"' | b'\'') = self.peek() {
                self.string(false)?
            } else {
                while self
                    .peek()
                    .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                {
                    self.at += 1;
                }
                if self.at == start {
                    return self.fail("a bare or quoted key");
                }
                self.text[start..self.at].to_owned()
            };
            if keys.len() as u64 >= u64::from(self.bounds.max_depth) {
                return self.limit("key depth", u64::from(self.bounds.max_depth));
            }
            self.charge(cost::key(decoded.len()))?;
            let key = Key {
                decoded,
                span: start..self.at,
            };
            if self.retain == Retain::Source {
                self.keys.push(key.clone());
            }
            keys.push(key);
            self.horizontal();
            if !self.eat(b'.') {
                return Ok(keys);
            }
        }
    }
    /// Append the source text up to the next quote, escape or control byte.
    /// The refusal is at the first scalar that exceeds the model allowance.
    #[expect(
        clippy::string_slice,
        reason = "The run starts at a scalar and ends at an ASCII byte or the end."
    )]
    fn run(&mut self, quote: u8, multiline: bool, result: &mut String) -> Result<(), Error> {
        let rest = &self.text[self.at..];
        let stop = rest.bytes().position(|byte| {
            byte == quote
                || byte == b'\\' && quote == b'"'
                || byte < 0x20 && byte != b'\t'
                || byte == 0x7f
        });
        let run = &rest[..stop.unwrap_or(rest.len())];
        let required = result.len() + run.len();
        let allowance = self.bounds.max_model_bytes.saturating_sub(self.retained);
        if required as u64 > allowance {
            self.at += run
                .char_indices()
                .map(|(at, scalar)| at + scalar.len_utf8())
                .find(|end| (result.len() + end) as u64 > allowance)
                .unwrap_or(run.len());
            return self.limit("model bytes", self.bounds.max_model_bytes);
        }
        if required > result.capacity() {
            // A run that ends a single-line string is its last text. Otherwise
            // round up, so later growth stays amortized.
            let last = !multiline && rest.as_bytes().get(run.len()) == Some(&quote);
            let capacity = if last {
                required
            } else {
                required
                    .max(8)
                    .checked_next_power_of_two()
                    .unwrap_or(required)
            };
            result.reserve_exact(capacity - result.len());
        }
        result.push_str(run);
        self.at += run.len();
        Ok(())
    }
    #[expect(clippy::expect_used, reason = "Invariant: string called at a quote.")]
    #[expect(
        clippy::too_many_lines,
        reason = "Keep the grammar transitions together with their shared cursor and error positions."
    )]
    fn string(&mut self, allow_multiline: bool) -> Result<String, Error> {
        let quote = self.peek().expect("string called at a quote");
        self.at += 1;
        let multiline = self.text.as_bytes().get(self.at..self.at + 2) == Some(&[quote, quote]);
        if multiline {
            if !allow_multiline {
                return self.fail("quoted keys cannot use multiline strings");
            }
            self.at += 2;
            if matches!(self.peek(), Some(b'\n' | b'\r')) {
                self.newline()?;
            }
        }
        let mut result = String::new();
        loop {
            let Some(byte) = self.peek() else {
                return self.fail("a closing string delimiter");
            };
            if byte == quote {
                let count = self.text.as_bytes()[self.at..]
                    .iter()
                    .take_while(|&&b| b == quote)
                    .count();
                if !multiline {
                    self.at += 1;
                    return Ok(result);
                }
                if count >= 3 {
                    if count > 5 {
                        return self.fail("at most two quotes before a multiline delimiter");
                    }
                    for _ in 3..count {
                        result.push(char::from(quote));
                    }
                    self.at += count;
                    return Ok(result);
                }
                for _ in 0..count {
                    result.push(char::from(quote));
                }
                self.at += count;
            } else if byte == b'\\' && quote == b'"' {
                let escape_at = self.at;
                self.at += 1;
                if multiline && matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                    self.horizontal();
                    self.newline()?;
                    loop {
                        self.horizontal();
                        if matches!(self.peek(), Some(b'\n' | b'\r')) {
                            self.newline()?;
                        } else {
                            break;
                        }
                    }
                    continue;
                }
                let scalar = match self.peek() {
                    Some(b'u' | b'U') => {
                        let (scalar, used) =
                            purrdf_lex::terminals::decode_uchar(&self.text.as_bytes()[escape_at..])
                                .map_err(|_invalid| Error::Syntax {
                                    location: self.location(),
                                    expected: "a Unicode scalar escape",
                                })?;
                        self.at = escape_at + used;
                        scalar
                    }
                    Some(b'x') => {
                        let digits = self
                            .text
                            .as_bytes()
                            .get(self.at + 1..self.at + 3)
                            .ok_or_else(|| Error::Syntax {
                                location: self.location(),
                                expected: "two hexadecimal digits",
                            })?;
                        let encoded = [b'\\', b'u', b'0', b'0', digits[0], digits[1]];
                        let (scalar, _) =
                            purrdf_lex::terminals::decode_uchar(&encoded).map_err(|_invalid| {
                                Error::Syntax {
                                    location: self.location(),
                                    expected: "two hexadecimal digits",
                                }
                            })?;
                        self.at += 3;
                        scalar
                    }
                    Some(b'e') => {
                        self.at += 1;
                        '\u{1b}'
                    }
                    Some(b'\'') | None => return self.fail("a TOML basic-string escape"),
                    Some(letter) => {
                        let scalar =
                            purrdf_lex::terminals::echar_value(letter).ok_or_else(|| {
                                Error::Syntax {
                                    location: self.location(),
                                    expected: "a TOML basic-string escape",
                                }
                            })?;
                        self.at += 1;
                        scalar
                    }
                };
                result.push(scalar);
            } else if matches!(byte, b'\n' | b'\r') {
                if !multiline {
                    return self.fail("single-line string without a newline");
                }
                self.newline()?;
                result.push('\n');
            } else {
                if byte < 0x20 && byte != b'\t' || byte == 0x7f {
                    return self.fail("an escaped string control character");
                }
                self.run(quote, multiline, &mut result)?;
            }
            if result.len() as u64 > self.bounds.max_model_bytes.saturating_sub(self.retained) {
                return self.limit("model bytes", self.bounds.max_model_bytes);
            }
        }
    }
    #[expect(
        clippy::expect_used,
        clippy::unwrap_in_result,
        reason = "Invariant: writing into String."
    )]
    fn add(
        &mut self,
        parent: Option<usize>,
        key: Option<Key>,
        kind: Kind,
        span: Range<usize>,
    ) -> Result<usize, Error> {
        if self.nodes.len() as u64 >= u64::from(self.bounds.max_nodes) {
            return self.limit("nodes", u64::from(self.bounds.max_nodes));
        }
        let depth = parent.map_or(0, |p| self.nodes[p].depth + 1);
        if depth > self.bounds.max_depth {
            return self.limit("depth", u64::from(self.bounds.max_depth));
        }
        let ordinal = parent.map_or(0, |parent| self.nodes[parent].children.len());
        let mut path = String::new();
        if let Some(parent) = parent {
            let above = &self.nodes[parent].path;
            let name = key.as_ref().map(|key| key.decoded.as_str());
            path.reserve_exact(cost::path_len(above.len(), name, ordinal));
            path.push_str(above);
            if let Some(name) = name {
                purrdf_lex::json_pointer::push_token(&mut path, name);
            } else {
                use std::fmt::Write as _;
                write!(path, "/{ordinal}").expect("writing into String");
            }
        }
        let scalar_bytes = match &kind {
            Kind::Scalar(
                Scalar::String(s)
                | Scalar::OffsetDateTime(s)
                | Scalar::LocalDateTime(s)
                | Scalar::LocalDate(s)
                | Scalar::LocalTime(s),
            ) => s.len(),
            _ => 0,
        };
        debug_assert_eq!(
            path.len(),
            parent.map_or(0, |p| cost::path_len(
                self.nodes[p].path.len(),
                key.as_ref().map(|key| key.decoded.as_str()),
                ordinal,
            )),
            "the writer prices the pointer this parser builds",
        );
        self.charge(cost::node(
            path.len(),
            scalar_bytes,
            key.as_ref().map(|key| key.decoded.len()),
        ))?;
        let index = self.nodes.len();
        if let Some(parent) = parent {
            if let Some(key) = &key {
                let name = self.name(key)?;
                let std::collections::btree_map::Entry::Vacant(entry) =
                    self.names.entry((parent, name))
                else {
                    return self.fail("a key or table may only be defined once");
                };
                entry.insert(index);
            }
            self.nodes[parent].children.push(index);
        }
        self.nodes.push(Node {
            kind,
            span,
            key,
            parent,
            ordinal,
            children: Vec::new(),
            path,
            depth,
            sealed: false,
        });
        Ok(index)
    }
    /// The name-index entry of a key, borrowed when the source spells the
    /// decoded text itself, between quotes or bare.
    #[expect(
        clippy::string_slice,
        reason = "A key span covers one complete source token."
    )]
    fn name(&self, key: &Key) -> Result<Cow<'a, str>, StorageError> {
        let token = &self.text[key.span.clone()];
        let spelled = token
            .strip_prefix(['"', '\''])
            .and_then(|rest| rest.strip_suffix(['"', '\'']))
            .unwrap_or(token);
        if spelled == key.decoded {
            Ok(Cow::Borrowed(spelled))
        } else {
            Memory::new(&mut Resident)
                .string(&key.decoded)
                .map(Cow::Owned)
        }
    }
    fn child(&self, parent: usize, key: &Key) -> Option<usize> {
        self.names
            .get(&(parent, Cow::Borrowed(key.decoded.as_str())))
            .copied()
    }
    #[expect(
        clippy::expect_used,
        reason = "Invariant: an array-of-tables has its first element."
    )]
    fn descend(&mut self, mut parent: usize, keys: &[Key], dotted: bool) -> Result<usize, Error> {
        for key in keys {
            if self.nodes[parent].sealed {
                return self.fail("inline tables cannot be extended outside their braces");
            }
            let node = match self.child(parent, key) {
                Some(node) => node,
                None => self.add(
                    Some(parent),
                    Some(key.clone()),
                    Kind::Table(if dotted {
                        TableOrigin::Dotted
                    } else {
                        TableOrigin::Implicit
                    }),
                    key.span.clone(),
                )?,
            };
            match self.nodes[node].kind {
                Kind::ArrayOfTables if !dotted => {
                    parent = *self.nodes[node]
                        .children
                        .last()
                        .expect("an array-of-tables has its first element");
                }
                Kind::Table(origin)
                    if !self.nodes[node].sealed && (!dotted || origin != TableOrigin::Explicit) =>
                {
                    parent = node;
                }
                _ => {
                    return self.fail("a traversable table that has not been explicitly redefined");
                }
            }
        }
        Ok(parent)
    }
    #[expect(clippy::expect_used, reason = "Invariant: keys are nonempty.")]
    fn assignment(&mut self, parent: usize, keys: &[Key]) -> Result<(usize, Key), Error> {
        let (key, prefix) = keys.split_last().expect("keys are nonempty");
        let parent = self.descend(parent, prefix, true)?;
        if self.nodes[parent].sealed || self.child(parent, key).is_some() {
            return self.fail("an unused key in an open table");
        }
        Ok((parent, key.clone()))
    }
    #[expect(clippy::expect_used, reason = "Invariant: header keys are nonempty.")]
    fn header(&mut self, keys: &[Key], array: bool, span: Range<usize>) -> Result<usize, Error> {
        let (key, prefix) = keys.split_last().expect("header keys are nonempty");
        let parent = self.descend(0, prefix, false)?;
        if self.nodes[parent].sealed {
            return self.fail("an open table for the declaration");
        }
        let existing = self.child(parent, key);
        if array {
            let array = match existing {
                Some(node) if self.nodes[node].kind == Kind::ArrayOfTables => node,
                Some(_) => {
                    return self
                        .fail("array-of-table declaration cannot replace a table or static array");
                }
                None => self.add(
                    Some(parent),
                    Some(key.clone()),
                    Kind::ArrayOfTables,
                    span.clone(),
                )?,
            };
            self.add(
                Some(array),
                None,
                Kind::Table(TableOrigin::ArrayElement),
                span,
            )
        } else {
            match existing {
                Some(node) if self.nodes[node].kind == Kind::Table(TableOrigin::Implicit) => {
                    self.nodes[node].kind = Kind::Table(TableOrigin::Explicit);
                    Ok(node)
                }
                Some(_) => self.fail("a table must not be declared twice or replace a value"),
                None => self.add(
                    Some(parent),
                    Some(key.clone()),
                    Kind::Table(TableOrigin::Explicit),
                    span,
                ),
            }
        }
    }
    #[expect(
        clippy::string_slice,
        reason = "The cursor advances by complete scalars or ASCII punctuation."
    )]
    #[expect(clippy::expect_used, reason = "Invariant: peek found a scalar.")]
    fn start_value(&mut self, parent: usize, key: Option<Key>) -> Result<(usize, bool), Error> {
        let start = self.at;
        let kind = match self.peek() {
            Some(b'[') => {
                self.at += 1;
                Kind::Array
            }
            Some(b'{') => {
                self.at += 1;
                Kind::Table(TableOrigin::Inline)
            }
            Some(b'"' | b'\'') => Kind::Scalar(Scalar::String(self.string(true)?)),
            _ => {
                while let Some(byte) = self.peek() {
                    if matches!(byte, b'\t' | b'\n' | b'\r' | b',' | b']' | b'}' | b'#') {
                        break;
                    }
                    if byte == b' ' {
                        let bytes = self.text.as_bytes();
                        let date_separator = self.at == start + 10
                            && has_temporal_prefix(&bytes[start..self.at], 4, b'-')
                            && bytes.get(self.at + 3) == Some(&b':');
                        if !date_separator {
                            break;
                        }
                    }
                    let scalar = self.text[self.at..]
                        .chars()
                        .next()
                        .expect("peek found a scalar");
                    self.at += scalar.len_utf8();
                }
                let raw = &self.text[start..self.at];
                let bytes = raw.as_bytes();
                let value =
                    if has_temporal_prefix(bytes, 4, b'-') || has_temporal_prefix(bytes, 2, b':') {
                        temporal(raw, &mut Memory::new(&mut Resident))?
                    } else {
                        match atom(raw, self.integers) {
                            Atom::Scalar(scalar) => Some(scalar),
                            Atom::IntegerRange => {
                                self.at = start;
                                return Err(Error::IntegerRange {
                                    location: self.location(),
                                    integers: self.integers,
                                });
                            }
                            Atom::Malformed => None,
                        }
                    };
                let scalar = value.ok_or_else(|| Error::Syntax {
                    location: self.location(),
                    expected: "a TOML scalar value",
                })?;
                Kind::Scalar(scalar)
            }
        };
        let container = !matches!(kind, Kind::Scalar(_));
        self.add(Some(parent), key, kind, start..self.at)
            .map(|node| (node, container))
    }
    #[expect(clippy::expect_used, reason = "Invariant: the current frame exists.")]
    fn value(&mut self, parent: usize, key: Option<Key>) -> Result<usize, Error> {
        let (root, container) = self.start_value(parent, key)?;
        if !container {
            return Ok(root);
        }
        // The boolean records whether a value was completed and needs a comma.
        let mut frames = vec![(root, false)];
        while let Some(&(node, after)) = frames.last() {
            self.space(true)?;
            let inline = matches!(self.nodes[node].kind, Kind::Table(_));
            let close = if inline { b'}' } else { b']' };
            if self.eat(close) {
                self.nodes[node].span.end = self.at;
                if inline {
                    for nested in &mut self.nodes[node..] {
                        nested.sealed = true;
                    }
                }
                frames.pop();
                continue;
            }
            if after {
                self.expect(b',')?;
                frames.last_mut().expect("the current frame exists").1 = false;
                continue;
            }
            let (parent, key) = if inline {
                let keys = self.keys()?;
                self.expect(b'=')?;
                self.horizontal();
                let (parent, key) = self.assignment(node, &keys)?;
                (parent, Some(key))
            } else {
                (node, None)
            };
            let (child, container) = self.start_value(parent, key)?;
            frames.last_mut().expect("the current frame exists").1 = true;
            if container {
                frames.push((child, false));
            }
        }
        Ok(root)
    }
}

fn has_temporal_prefix(bytes: &[u8], digits: usize, separator: u8) -> bool {
    bytes.get(digits) == Some(&separator) && bytes[..digits].iter().all(u8::is_ascii_digit)
}

/// Digits without their group separators.
fn ungrouped(digits: &str) -> Cow<'_, str> {
    if digits.contains('_') {
        Cow::Owned(digits.replace('_', ""))
    } else {
        Cow::Borrowed(digits)
    }
}

fn digit_group(text: &str, radix: u32) -> bool {
    !text.is_empty()
        && text
            .split('_')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii() && c.is_digit(radix)))
}

/// The reading of one unquoted value that is no date or time.
enum Atom {
    Scalar(Scalar),
    /// Well-formed digits outside the admitted integers.
    IntegerRange,
    Malformed,
}

/// Classify the value of digits that already satisfy the grammar, so that a
/// failed conversion can only be an overflow.
fn in_range(value: Result<i128, ParseIntError>, integers: Integers) -> Atom {
    value
        .ok()
        .and_then(|value| integers.admit(value))
        .map_or(Atom::IntegerRange, Atom::Scalar)
}

#[expect(
    clippy::string_slice,
    reason = "The cursor advances by complete scalars or ASCII punctuation."
)]
fn atom(raw: &str, integers: Integers) -> Atom {
    match raw {
        "true" => return Atom::Scalar(Scalar::Boolean(true)),
        "false" => return Atom::Scalar(Scalar::Boolean(false)),
        "inf" | "+inf" | "-inf" => {
            return Atom::Scalar(Scalar::Float(Float::Infinity {
                negative: raw.starts_with('-'),
            }));
        }
        "nan" | "+nan" | "-nan" => {
            return Atom::Scalar(Scalar::Float(Float::Nan {
                negative: raw.starts_with('-'),
            }));
        }
        _ => {}
    }
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = raw.strip_prefix(prefix) {
            if !digit_group(digits, radix) {
                return Atom::Malformed;
            }
            return in_range(i128::from_str_radix(&ungrouped(digits), radix), integers);
        }
    }
    let unsigned = raw.strip_prefix(['+', '-']).unwrap_or(raw);
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(at) => (&unsigned[..at], Some(&unsigned[at + 1..])),
        None => (unsigned, None),
    };
    let (integer, fraction) = match mantissa.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (mantissa, None),
    };
    if !digit_group(integer, 10) || integer.starts_with('0') && integer.len() > 1 {
        return Atom::Malformed;
    }
    if fraction.is_some_and(|part| !digit_group(part, 10))
        || exponent
            .is_some_and(|part| !digit_group(part.strip_prefix(['+', '-']).unwrap_or(part), 10))
    {
        return Atom::Malformed;
    }
    let normalized = ungrouped(raw);
    if fraction.is_none() && exponent.is_none() {
        return in_range(normalized.parse(), integers);
    }
    match normalized.parse::<f64>() {
        Ok(value) if value.is_finite() => Atom::Scalar(Scalar::Float(Float::Finite(value))),
        _ => Atom::Malformed,
    }
}

pub(crate) fn temporal(
    raw: &str,
    memory: &mut Memory<'_, impl Admission>,
) -> Result<Option<Scalar>, StorageError> {
    use purrdf_xsd::rfc3339::{self, LeapSecond, Separator};
    if raw.len() == 10 && raw.as_bytes().get(4) == Some(&b'-') {
        return if rfc3339::parse_date(raw).is_ok() {
            memory.string(raw).map(|text| Some(Scalar::LocalDate(text)))
        } else {
            Ok(None)
        };
    }
    let time_at = if raw.as_bytes().get(4) == Some(&b'-') {
        11
    } else {
        0
    };
    let Some(time) = raw.get(time_at..) else {
        return Ok(None);
    };
    if time.len() < 5 {
        return Ok(None);
    }
    let offset = time.contains(['Z', 'z', '+', '-']);
    if time_at == 0 && offset {
        return Ok(None);
    }
    // Admit both omitted seconds and the temporary validator suffix before
    // building the spelling. The suffix never becomes part of a local value.
    let omitted =
        time.len() == 5 || matches!(time.as_bytes().get(5), Some(b'Z' | b'z' | b'+' | b'-'));
    let extra = if omitted { 3 } else { 0 } + usize::from(!offset);
    let capacity = raw
        .len()
        .checked_add(extra)
        .ok_or(StorageError::SizeOverflow)?;
    let mut normalized = String::new();
    memory.reserve_string(&mut normalized, capacity)?;
    if omitted {
        // It is safe to split before an ASCII offset marker or at the end.
        let (head, tail) = raw.split_at(time_at + 5);
        normalized.push_str(head);
        normalized.push_str(":00");
        normalized.push_str(tail);
    } else {
        normalized.push_str(raw);
    }
    if !offset {
        normalized.push('Z');
    }
    let valid = if time_at == 0 {
        rfc3339::parse_time(&normalized).is_ok()
    } else {
        rfc3339::parse(&normalized, Separator::GtsSpaceAllowed, LeapSecond::AnyDay).is_ok()
    };
    if !valid {
        memory.release_string(normalized)?;
        return Ok(None);
    }
    if !offset {
        normalized.pop();
    }
    Ok(Some(if offset {
        Scalar::OffsetDateTime(normalized)
    } else if time_at == 0 {
        Scalar::LocalTime(normalized)
    } else {
        Scalar::LocalDateTime(normalized)
    }))
}
