// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::lex::{CollectionStyle, NodeId, NodeKind, SyntaxEntry, SyntaxNode, SyntaxStream};
use crate::operation::locate::{Fault, Location, Step, newline};
use std::borrow::Cow;

/// Shared anchors are read-only, including through their original names.
#[derive(Default)]
pub(crate) struct Shared(Vec<NodeId>);

impl Shared {
    pub(crate) fn collect(arena: &SyntaxStream<'_>, scratch: usize) -> Result<Self, Fault> {
        let targets = || {
            arena.nodes().filter_map(|(_, n)| match n.kind {
                NodeKind::Alias { target, .. } => Some(target),
                _ => None,
            })
        };
        let count = targets().count();
        if count > scratch / size_of::<NodeId>() {
            return Err(Fault::Limit);
        }
        let mut ids = Vec::new();
        ids.try_reserve_exact(count)
            .map_err(|_reserve| Fault::Limit)?;
        ids.extend(targets());
        ids.sort_unstable();
        Ok(Self(ids))
    }

    pub(crate) fn bytes(&self) -> usize {
        size_of_val(self.0.as_slice())
    }

    fn unshared<'a>(
        &self,
        arena: &'a SyntaxStream<'_>,
        id: NodeId,
    ) -> Result<&'a SyntaxNode, Fault> {
        let node = arena.node(id).ok_or(Fault::Selection)?;
        if matches!(node.kind, NodeKind::Alias { .. })
            || (node.anchor.is_some() && self.0.binary_search(&id).is_ok())
        {
            return Err(Fault::Selection);
        }
        Ok(node)
    }
}

// A node span includes its properties. Skip the last property and its
// contiguous presentation bytes without scanning inside tags or comments.
fn mapping_start(arena: &SyntaxStream<'_>, node: &SyntaxNode) -> usize {
    let Some(mut at) = node
        .tag
        .into_iter()
        .chain(node.anchor)
        .map(|span| span.end)
        .max()
    else {
        return node.span.start;
    };
    let trivia = arena.trivia();
    for item in &trivia[trivia.partition_point(|item| item.span.start < at)..] {
        if item.span.start != at {
            break;
        }
        at = item.span.end;
    }
    at
}

fn lookup(
    shared: &Shared,
    arena: &SyntaxStream<'_>,
    entries: &[SyntaxEntry],
    name: &str,
) -> Result<Option<NodeId>, Fault> {
    let mut found = None;
    for entry in entries {
        let key = arena
            .resolve_alias(entry.key)
            .and_then(|id| arena.node(id))
            .ok_or(Fault::Selection)?;
        if matches!(&key.kind, NodeKind::Scalar(scalar) if scalar.text == name) {
            shared.unshared(arena, entry.key)?;
            if found.is_some() {
                return Err(Fault::Selection);
            }
            found = Some(entry.value);
        }
    }
    Ok(found)
}

pub(crate) fn locate<'a>(
    shared: &Shared,
    arena: &SyntaxStream<'a>,
    steps: &[Step<'_>],
    insert: Option<&str>,
    scratch: usize,
) -> Result<Location<'a>, Fault> {
    let [doc] = arena.documents() else {
        return Err(Fault::Selection);
    };
    let mut id = doc.root;
    for step in steps {
        let node = shared.unshared(arena, id)?;
        id = match (&node.kind, *step) {
            (NodeKind::Sequence { items, .. }, Step::Index(index)) => items.get(index).copied(),
            (NodeKind::Mapping { entries, .. }, Step::Key(name)) => {
                lookup(shared, arena, entries, name)?
            }
            _ => None,
        }
        .ok_or(Fault::Selection)?;
    }
    let node = shared.unshared(arena, id)?;
    match (insert, &node.kind) {
        (None, NodeKind::Scalar(scalar)) if scalar.block.is_none() && node.tag.is_none() => {
            let raw = scalar.raw;
            if raw.start == raw.end {
                return Err(Fault::Selection);
            }
            Ok(Location::Token(raw.start..raw.end))
        }
        (Some(name), NodeKind::Mapping { entries, style }) => {
            if lookup(shared, arena, entries, name)?.is_some() {
                return Err(Fault::Selection);
            }
            insertion(arena, node, entries, *style, scratch)
        }
        (None, NodeKind::Mapping { .. } | NodeKind::Sequence { .. }) => Err(Fault::Compound),
        _ => Err(Fault::Selection),
    }
}

#[expect(
    clippy::string_slice,
    reason = "The scanner supplies complete token boundaries."
)]
fn insertion<'a>(
    arena: &SyntaxStream<'a>,
    node: &SyntaxNode,
    entries: &[SyntaxEntry],
    style: CollectionStyle,
    scratch: usize,
) -> Result<Location<'a>, Fault> {
    let source = arena.source();
    let span = node.span;
    let at = mapping_start(arena, node);
    if style == CollectionStyle::Flow {
        // A single pair in a flow sequence can omit the braces.
        if source.as_bytes().get(at) != Some(&b'{') {
            // The explicit key indicator belongs inside the new braces.
            let start = entries
                .first()
                .and_then(|entry| arena.node(entry.key))
                .and_then(|key| key.explicit_key)
                .map_or(at, |question| question.start);
            return Ok(Location::FlowPair(start..span.end));
        }
        let at = at + 1;
        let suffix = if entries.is_empty() { "" } else { ", " };
        Ok(Location::Member {
            at,
            prefix: Cow::Borrowed(""),
            separator: ": ",
            suffix,
            indent: Cow::Borrowed(""),
        })
    } else {
        // The first entry follows indentation and any sequence
        // indicators on its line.
        let indent = source[..at]
            .rsplit(['\r', '\n'])
            .next()
            .unwrap_or_default()
            .trim_start_matches('\u{feff}');
        if !indent.chars().all(|c| matches!(c, ' ' | '\t' | '-')) {
            return Err(Fault::Selection);
        }
        let indent = if indent.contains('-') {
            let mut column = String::new();
            if indent.len() > scratch {
                return Err(Fault::Limit);
            }
            column
                .try_reserve_exact(indent.len())
                .map_err(|_reserve| Fault::Limit)?;
            // Every admitted character takes one byte. Replacing
            // a dash with a space preserves the reserved length.
            for character in indent.chars() {
                column.push(if character == '-' { ' ' } else { character });
            }
            Cow::Owned(column)
        } else {
            Cow::Borrowed(indent)
        };
        Ok(Location::Member {
            at,
            prefix: Cow::Borrowed(""),
            separator: ": ",
            suffix: newline(source),
            indent,
        })
    }
}
