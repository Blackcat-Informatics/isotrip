// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

use super::{Key, Kind, Node, Statement, TableOrigin};
use crate::operation::locate::{Fault, Location, Step, newline};
use std::borrow::Cow;

pub(crate) struct Document<'a> {
    pub(crate) text: &'a str,
    pub(crate) nodes: &'a [Node],
    pub(crate) statements: &'a [Statement],
    pub(crate) keys: &'a [Key],
}

impl<'a> Document<'a> {
    #[expect(
        clippy::string_slice,
        reason = "The scanner supplies complete token boundaries."
    )]
    pub(crate) fn locate(
        &self,
        steps: &[Step<'_>],
        insert: Option<&str>,
        scratch: usize,
    ) -> Result<Location<'a>, Fault> {
        let source = self.text;
        let mut index = 0;
        for step in steps {
            let node = &self.nodes[index];
            index = match (&node.kind, step) {
                (Kind::Array | Kind::ArrayOfTables, Step::Index(n)) => {
                    node.children.get(*n).copied()
                }
                (Kind::Table(_), Step::Key(name)) => node.children.iter().copied().find(|&i| {
                    self.nodes[i]
                        .key
                        .as_ref()
                        .is_some_and(|k| k.decoded == *name)
                }),
                _ => None,
            }
            .ok_or(Fault::Selection)?;
        }
        let node = &self.nodes[index];
        let Some(name) = insert else {
            if !matches!(node.kind, Kind::Scalar(_)) {
                return Err(Fault::Compound);
            }
            return Ok(Location::Token(node.span.clone()));
        };
        if node.children.iter().any(|&i| {
            self.nodes[i]
                .key
                .as_ref()
                .is_some_and(|k| k.decoded == name)
        }) {
            return Err(Fault::Selection);
        }
        if steps.is_empty() {
            let at = source.len() - source.trim_start_matches('\u{feff}').len();
            return Ok(Location::Member {
                at,
                prefix: Cow::Borrowed(""),
                separator: " = ",
                suffix: newline(source),
                indent: Cow::Borrowed(""),
            });
        }
        match node.kind {
            Kind::Table(TableOrigin::Explicit | TableOrigin::ArrayElement) => {
                let header = self
                    .statements
                    .iter()
                    .find(|statement| statement.header && statement.node == index)
                    .ok_or(Fault::Selection)?;
                // The new entry opens the table's body, on the line after
                // its header and trailing comment.
                let end = header.span.end;
                let (at, prefix) = match source[end..].find('\n') {
                    Some(offset) => (end + offset + 1, ""),
                    None => (source.len(), newline(source)),
                };
                Ok(Location::Member {
                    at,
                    prefix: Cow::Borrowed(prefix),
                    separator: " = ",
                    suffix: newline(source),
                    indent: Cow::Borrowed(""),
                })
            }
            Kind::Table(TableOrigin::Inline) => Ok(Location::Member {
                at: node.span.start + 1,
                prefix: Cow::Borrowed(""),
                separator: " = ",
                suffix: if node.children.is_empty() { "" } else { ", " },
                indent: Cow::Borrowed(""),
            }),
            Kind::Table(TableOrigin::Dotted) => self.dotted_member(&node.span, node.sealed),
            Kind::Table(TableOrigin::Implicit) => self.implicit_member(index, node, scratch),
            _ => Err(Fault::Selection),
        }
    }
    #[expect(
        clippy::string_slice,
        reason = "The cursor advances by complete scalars or ASCII punctuation."
    )]
    fn dotted_member(
        &self,
        span: &std::ops::Range<usize>,
        inline: bool,
    ) -> Result<Location<'a>, Fault> {
        let source = self.text;
        let keys = self.keys;
        let index = keys.partition_point(|key| key.span.start < span.start);
        let [key, next, ..] = &keys[index..] else {
            return Err(Fault::Selection);
        };
        if &key.span != span || source[key.span.end..next.span.start].trim_ascii() != "." {
            return Err(Fault::Selection);
        }
        // Use one authored dotted path, including its original quoting and
        // separators. Parent nodes may first occur on unrelated lines.
        let mut at = key.span.start;
        for preceding in keys[..index].iter().rev() {
            if source[preceding.span.end..at].trim_ascii() != "." {
                break;
            }
            at = preceding.span.start;
        }
        let (suffix, indent) = if inline {
            (", ", "")
        } else {
            (newline(source), line_indent(source, at))
        };
        Ok(Location::Member {
            at,
            prefix: Cow::Borrowed(&source[at..next.span.start]),
            separator: " = ",
            suffix,
            indent: Cow::Borrowed(indent),
        })
    }

    #[expect(
        clippy::string_slice,
        reason = "The cursor advances by complete scalars or ASCII punctuation."
    )]
    fn implicit_member(
        &self,
        id: usize,
        node: &Node,
        scratch: usize,
    ) -> Result<Location<'a>, Fault> {
        let source = self.text;
        let statements = self.statements;
        // An explicit declaration would block later dotted writes through this
        // table. Extend one of those writes if the source uses that spelling.
        if let Some(key) = statements
            .iter()
            .filter(|statement| !statement.header)
            .find_map(|statement| {
                let mut assigned = statement.node;
                for key in statement.keys.iter().rev() {
                    if assigned == id {
                        return Some(key);
                    }
                    assigned = self.nodes[assigned].parent?;
                }
                None
            })
        {
            return self.dotted_member(&key.span, false);
        }
        let index = statements.partition_point(|statement| statement.span.end <= node.span.start);
        let header = statements
            .get(index)
            .filter(|statement| statement.header && statement.span.contains(&node.span.start))
            .ok_or(Fault::Selection)?;
        let first = header.keys.first().ok_or(Fault::Selection)?;
        // A descendant header establishes an implicit parent. Declare that
        // parent immediately before it, leaving the descendant's body in scope.
        let at = header.span.start;
        let indent = line_indent(source, at);
        let newline = newline(source);
        let header_path = &source[first.span.start..node.span.end];
        let required = header_path
            .len()
            .saturating_add(newline.len())
            .saturating_add(indent.len())
            .saturating_add(2);
        if required > scratch {
            return Err(Fault::Limit);
        }
        let mut prefix = String::new();
        prefix
            .try_reserve_exact(required)
            .map_err(|_reserve| Fault::Limit)?;
        prefix.push('[');
        prefix.push_str(header_path);
        prefix.push(']');
        prefix.push_str(newline);
        prefix.push_str(indent);
        Ok(Location::Member {
            at,
            prefix: Cow::Owned(prefix),
            separator: " = ",
            suffix: newline,
            indent: Cow::Borrowed(indent),
        })
    }
}
#[expect(
    clippy::string_slice,
    reason = "The cursor advances by complete scalars or ASCII punctuation."
)]
fn line_indent(source: &str, at: usize) -> &str {
    let line = source[..at].rsplit(['\r', '\n']).next().unwrap_or_default();
    &line[line.trim_end_matches([' ', '\t']).len()..]
}
