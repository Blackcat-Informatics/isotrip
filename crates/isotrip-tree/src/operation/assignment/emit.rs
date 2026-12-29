// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use std::fmt;

use purrdf_lex::json_escape::{JsonEscapes, try_escape_body};

use super::{Bounds, Float, Scalar, cost};
use purrdf_lex::allocation::{Ceiling, Memory, StorageError};
use std::borrow::Cow;

pub(crate) enum Error {
    Storage(StorageError),
    Sink(std::io::Error),
    Limit(&'static str, u64),
    Invalid(&'static str),
}

#[derive(Debug)]
pub(crate) struct Account {
    ceiling: Ceiling,
    live: usize,
}

impl Account {
    pub(crate) fn new(maximum: u64) -> Self {
        Self {
            ceiling: Ceiling(usize::try_from(maximum).unwrap_or(usize::MAX)),
            live: 0,
        }
    }

    /// A copy with the same ceiling and live bytes, for a measuring pass.
    pub(crate) fn fork(&self) -> Self {
        Self {
            ceiling: Ceiling(self.ceiling.0),
            live: self.live,
        }
    }

    pub(crate) fn memory<T, E>(
        &mut self,
        use_memory: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut memory = Memory::resume(&mut self.ceiling, self.live);
        let result = use_memory(&mut memory);
        self.live = memory.admitted_bytes();
        result
    }

    fn reserve<T>(
        &mut self,
        body: impl FnOnce(&mut Memory<'_, Ceiling>) -> Result<T, StorageError>,
    ) -> Result<T, Error> {
        self.memory(body).map_err(Error::Storage)
    }
}

#[derive(Debug)]
pub(crate) enum Body {
    Table,
    Array,
    Atom(Scalar),
    Time(String),
}

#[derive(Debug)]
pub(crate) struct Node {
    pub(crate) parent: Option<usize>,
    pub(crate) key: Option<Cow<'static, str>>,
    pub(crate) body: Body,
    pub(crate) children: Vec<usize>,
    /// Length of the escaped JSON pointer the parser retains for this node.
    pub(crate) path_len: usize,
}

pub(crate) fn document<S: FnMut(&[u8]) -> std::io::Result<()>>(
    sink: S,
    nodes: &[Node],
    root: usize,
    account: &mut Account,
    bounds: Bounds,
    reader_bytes: u64,
) -> Result<(), Error> {
    let mut out = Output {
        reader: reader_bytes,
        reader_maximum: bounds.max_model_bytes,
        bounds,
        sink,
        left: bounds.max_source_bytes,
        maximum: bounds.max_source_bytes,
        error: None,
    };
    let mut table_pages = Vec::new();
    let mut fields = Vec::new();
    let mut names = Vec::new();
    let mut inline = Vec::new();
    account.reserve(|memory| memory.push(&mut table_pages, root))?;
    while let Some(table) = table_pages.pop() {
        if table != root {
            out.put("[[")?;
            let (keys, key_bytes) = out.key_path(nodes, table, root, account, &mut names)?;
            out.statement(keys, key_bytes)?;
            out.put("]]\n")?;
        }
        // A header changes the meaning of subsequent assignments. Complete
        // this page's dotted assignments before declaring any child arrays.
        let pending = table_pages.len();
        account.reserve(|memory| {
            memory.extend(&mut fields, nodes[table].children.iter().rev().copied())
        })?;
        while let Some(index) = fields.pop() {
            let node = &nodes[index];
            if matches!(node.body, Body::Table) && !node.children.is_empty() {
                account.reserve(|memory| {
                    memory.extend(&mut fields, node.children.iter().rev().copied())
                })?;
            } else if matches!(node.body, Body::Array)
                && !node.children.is_empty()
                && node
                    .children
                    .iter()
                    .all(|&child| matches!(nodes[child].body, Body::Table))
            {
                account.reserve(|memory| {
                    memory.extend(&mut table_pages, node.children.iter().copied())
                })?;
            } else {
                let (keys, key_bytes) = out.key_path(nodes, index, table, account, &mut names)?;
                out.statement(keys, key_bytes)?;
                out.put(" = ")?;
                out.value(nodes, index, account, &mut inline)?;
                out.put("\n")?;
            }
        }
        table_pages[pending..].reverse();
    }
    Ok(())
}

struct InlineFrame {
    node: usize,
    next: usize,
    table: bool,
}

struct Output<S> {
    sink: S,
    left: u64,
    maximum: u64,
    /// Bytes the reader retains for the document so far.
    reader: u64,
    reader_maximum: u64,
    bounds: Bounds,
    error: Option<Error>,
}

impl<S: FnMut(&[u8]) -> std::io::Result<()>> Output<S> {
    fn put(&mut self, text: &str) -> Result<(), Error> {
        self.left = self
            .left
            .checked_sub(text.len() as u64)
            .ok_or(Error::Limit("output bytes", self.maximum))?;
        (self.sink)(text.as_bytes()).map_err(Error::Sink)
    }

    /// Charge what the reader retains for one header or assignment.
    fn statement(&mut self, keys: usize, key_bytes: usize) -> Result<(), Error> {
        self.charge_reader(cost::statement(keys, key_bytes))
    }

    fn charge_reader(&mut self, bytes: u64) -> Result<(), Error> {
        self.reader = self.reader.saturating_add(bytes);
        if self.reader > self.reader_maximum {
            return Err(Error::Limit(
                "model bytes a reader must admit",
                self.bounds.max_model_bytes,
            ));
        }
        Ok(())
    }

    fn number(&mut self, arguments: fmt::Arguments<'_>) -> Result<(), Error> {
        fmt::write(self, arguments).map_err(|_invalid| {
            self.error
                .take()
                .unwrap_or(Error::Invalid("formattable TOML number"))
        })
    }

    fn string(&mut self, text: &str) -> Result<(), Error> {
        self.put("\"")?;
        // This shared spelling escapes DEL and emits neither surrogate pairs
        // nor slash escapes, so all its pieces are valid in TOML basic strings.
        try_escape_body(text, JsonEscapes::Controls, |piece| self.put(piece))?;
        self.put("\"")
    }

    fn key_path(
        &mut self,
        nodes: &[Node],
        mut at: usize,
        stop: usize,
        account: &mut Account,
        names: &mut Vec<usize>,
    ) -> Result<(usize, usize), Error> {
        while at != stop {
            if nodes[at].key.is_some() {
                account.reserve(|memory| memory.push(names, at))?;
            }
            at = nodes[at]
                .parent
                .ok_or(Error::Invalid("TOML table ancestor"))?;
        }
        let (mut keys, mut key_bytes) = (0_usize, 0_usize);
        while let Some(index) = names.pop() {
            key_bytes = key_bytes.saturating_add(self.key(&nodes[index])?);
            keys += 1;
            if !names.is_empty() {
                self.put(".")?;
            }
        }
        Ok((keys, key_bytes))
    }

    /// Write one key, charging the reader for it; returns its length.
    fn key(&mut self, node: &Node) -> Result<usize, Error> {
        let key = node
            .key
            .as_deref()
            .ok_or(Error::Invalid("named TOML member"))?;
        self.charge_reader(cost::key(key.len()))?;
        self.string(key)?;
        Ok(key.len())
    }

    fn value(
        &mut self,
        nodes: &[Node],
        index: usize,
        account: &mut Account,
        frames: &mut Vec<InlineFrame>,
    ) -> Result<(), Error> {
        self.inline_start(nodes, index, account, frames)?;
        while let Some(frame) = frames.last_mut() {
            let Some(&child) = nodes[frame.node].children.get(frame.next) else {
                let end = if frame.table { "}" } else { "]" };
                frames.pop();
                self.put(end)?;
                continue;
            };
            if frame.next != 0 {
                self.put(", ")?;
            }
            if frame.table {
                self.key(&nodes[child])?;
                self.put(" = ")?;
            }
            frame.next += 1;
            self.inline_start(nodes, child, account, frames)?;
        }
        Ok(())
    }

    fn inline_start(
        &mut self,
        nodes: &[Node],
        node: usize,
        account: &mut Account,
        frames: &mut Vec<InlineFrame>,
    ) -> Result<(), Error> {
        match &nodes[node].body {
            Body::Atom(value) => self.atom(value),
            Body::Time(value) => self.put(value),
            Body::Table | Body::Array => {
                let table = matches!(nodes[node].body, Body::Table);
                self.put(if table { "{" } else { "[" })?;
                account.reserve(|memory| {
                    memory.push(
                        frames,
                        InlineFrame {
                            node,
                            next: 0,
                            table,
                        },
                    )
                })
            }
        }
    }

    fn atom(&mut self, value: &Scalar) -> Result<(), Error> {
        match value {
            Scalar::String(text) => self.string(text),
            Scalar::Integer(value) => self.number(format_args!("{value}")),
            Scalar::Unsigned(value) => self.number(format_args!("{value}")),
            Scalar::Boolean(value) => self.put(if *value { "true" } else { "false" }),
            // Debug's round-trippable spelling includes a decimal point or
            // exponent even for integer-valued floats, including signed zero.
            Scalar::Float(Float::Finite(value)) => self.number(format_args!("{value:?}")),
            Scalar::Float(Float::Infinity { negative: false }) => self.put("inf"),
            Scalar::Float(Float::Infinity { negative: true }) => self.put("-inf"),
            Scalar::Float(Float::Nan { negative: false }) => self.put("nan"),
            Scalar::Float(Float::Nan { negative: true }) => self.put("-nan"),
            Scalar::OffsetDateTime(text)
            | Scalar::LocalDateTime(text)
            | Scalar::LocalDate(text)
            | Scalar::LocalTime(text) => self.put(text),
        }
    }
}

impl<S: FnMut(&[u8]) -> std::io::Result<()>> fmt::Write for Output<S> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.put(text).map_err(|error| {
            self.error = Some(error);
            fmt::Error
        })
    }
}
