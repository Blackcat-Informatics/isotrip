// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Physical lines and typed occurrence edits.
mod class;
pub use class::TagClasses;
mod edit;
mod scan;
use purrdf_hash::error::StructuredError;
use purrdf_lex::allocation::{Memory, Resident, StorageError};
use std::{fmt, ops::Range};
/// Inclusive admission limits for one document.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Total UTF-8 source bytes.
    pub bytes: u32,
    /// Physical lines and structural details combined.
    pub nodes: u32,
    /// Maximum heading star count.
    pub depth: u32,
}

/// Structural line or detail. Spelling in the graph is the variant name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// Heading line.
    Heading,
    /// Leading stars.
    Level,
    /// Configured task keyword.
    Todo,
    /// Priority cookie.
    Priority,
    /// Heading title.
    Title,
    /// Individual tag name.
    Tag,
    /// Planning line.
    Planning,
    /// Schedule keyword.
    Scheduled,
    /// Deadline keyword.
    Deadline,
    /// Completion keyword.
    Closed,
    /// Drawer opener.
    Drawer,
    /// Property drawer opener.
    Properties,
    /// Logbook opener.
    Logbook,
    /// Drawer terminator.
    EndDrawer,
    /// Property declaration.
    Property,
    /// Property key.
    Key,
    /// Property value.
    Value,
    /// Authored ID value.
    Id,
    /// Active or inactive timestamp.
    Timestamp,
    /// Repeater token.
    Repeater,
    /// Bracket link.
    Link,
    /// Attachment link.
    Attachment,
    /// Org citation.
    Citation,
    /// List item.
    ListItem,
    /// Checkbox cookie.
    Checkbox,
    /// Table row.
    Table,
    /// Source block opener.
    Source,
    /// Other block opener.
    Block,
    /// Opaque block body.
    Body,
    /// Matching block terminator.
    EndBlock,
    /// Comment line.
    Comment,
    /// Keyword or include.
    Directive,
    /// Diary expression.
    Diary,
    /// Unclassified line.
    Text,
    /// Blank line.
    Blank,
}

impl Kind {
    /// Resolve an exact occurrence type name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        [
            Self::Heading,
            Self::Level,
            Self::Todo,
            Self::Priority,
            Self::Title,
            Self::Tag,
            Self::Planning,
            Self::Scheduled,
            Self::Deadline,
            Self::Closed,
            Self::Drawer,
            Self::Properties,
            Self::Logbook,
            Self::EndDrawer,
            Self::Property,
            Self::Key,
            Self::Value,
            Self::Id,
            Self::Timestamp,
            Self::Repeater,
            Self::Link,
            Self::Attachment,
            Self::Citation,
            Self::ListItem,
            Self::Checkbox,
            Self::Table,
            Self::Source,
            Self::Block,
            Self::Body,
            Self::EndBlock,
            Self::Comment,
            Self::Directive,
            Self::Diary,
            Self::Text,
            Self::Blank,
        ]
        .into_iter()
        .find(|k| k.name() == name)
    }

    /// The variant name, which is also the local name of its RDF class.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Heading => "Heading",
            Self::Level => "Level",
            Self::Todo => "Todo",
            Self::Priority => "Priority",
            Self::Title => "Title",
            Self::Tag => "Tag",
            Self::Planning => "Planning",
            Self::Scheduled => "Scheduled",
            Self::Deadline => "Deadline",
            Self::Closed => "Closed",
            Self::Drawer => "Drawer",
            Self::Properties => "Properties",
            Self::Logbook => "Logbook",
            Self::EndDrawer => "EndDrawer",
            Self::Property => "Property",
            Self::Key => "Key",
            Self::Value => "Value",
            Self::Id => "Id",
            Self::Timestamp => "Timestamp",
            Self::Repeater => "Repeater",
            Self::Link => "Link",
            Self::Attachment => "Attachment",
            Self::Citation => "Citation",
            Self::ListItem => "ListItem",
            Self::Checkbox => "Checkbox",
            Self::Table => "Table",
            Self::Source => "Source",
            Self::Block => "Block",
            Self::Body => "Body",
            Self::EndBlock => "EndBlock",
            Self::Comment => "Comment",
            Self::Directive => "Directive",
            Self::Diary => "Diary",
            Self::Text => "Text",
            Self::Blank => "Blank",
        }
    }
}

/// A physical line covers its ending. Detail spans cover their exact lexical form.
#[derive(Clone, Debug)]
pub struct Node {
    /// Recognized syntax.
    pub kind: Kind,
    /// Half-open byte offsets into the source.
    pub span: Range<usize>,
    /// Index of the containing occurrence, or none at document level.
    pub parent: Option<usize>,
    /// Whether this is a member of the disjoint line cover.
    pub line: bool,
}

/// One whole line to insert. The text carries no line ending; the document's
/// own ending is appended.
#[derive(Clone, Copy, Debug)]
pub struct NewLine<'a> {
    /// The kind the line must parse as.
    pub kind: Kind,
    /// Exact spelling without a line ending.
    pub text: &'a str,
}

/// A localized change selected against one immutable document revision.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Edit<'a> {
    /// Replace the spelling of one detail, or the content of one line without
    /// its ending, by `value`. The occurrence must be of `kind` and parse as
    /// that kind afterwards.
    Replace {
        /// Zero-based node ordinal.
        index: usize,
        /// Required syntactic type.
        kind: Kind,
        /// Exact replacement spelling.
        value: &'a str,
    },
    /// Insert whole lines before the line `before`, or at the end of the
    /// document when `before` is the node count. Each inserted line parses as
    /// its stated kind with parent `under` (a line ordinal, or none for the
    /// document level) or an earlier line of the same insertion.
    Insert {
        /// Line ordinal to insert before, or the node count.
        before: usize,
        /// Line ordinal of the containing occurrence, or none.
        under: Option<usize>,
        /// Lines in order.
        lines: &'a [NewLine<'a>],
    },
    /// Remove one whole line with its ending. The line must be of `kind`.
    Remove {
        /// Zero-based node ordinal of a line.
        index: usize,
        /// Required syntactic type.
        kind: Kind,
    },
}

/// Reason a typed edit was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditFault {
    /// The occurrence ordinal is past the end of the revision.
    UnknownOccurrence,
    /// The occurrence is not of the stated kind; the stated and the found kind.
    WrongKind(Kind, Kind),
    /// The occurrence is a line where only a detail applies, or a detail where
    /// only a line applies.
    LineMismatch,
    /// The field is protected, or a heading replacement changes the level: an
    /// ID, a heading level or a property key.
    Protected(Kind),
    /// A replacement or line contains a carriage return or line feed.
    LineBreak,
    /// The edit starts inside the range of an earlier edit.
    Overlap,
    /// The edit starts before an earlier edit.
    Unordered,
    /// The edit changes or removes the authored ID of a surviving heading or
    /// of the zeroth-section drawer, which names the document.
    IdentityChanged,
    /// The edit makes an authored ID appear on more than one property.
    RepeatedId,
    /// The edit leaves a heading with more than one authored ID.
    MultipleIds,
    /// An untouched line or detail reparses with a different kind, parent or
    /// spelling, or the line sequence differs from the expected one.
    Restructured,
    /// A replaced or inserted line or detail reparses with a different kind,
    /// parent or spelling than the edit states.
    Misparsed,
}

impl fmt::Display for EditFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOccurrence => f.write_str("the occurrence does not exist"),
            Self::WrongKind(stated, found) => {
                write!(
                    f,
                    "stated kind {} but the occurrence is {}",
                    stated.name(),
                    found.name()
                )
            }
            Self::LineMismatch => {
                f.write_str("a line was given where a detail applies, or the reverse")
            }
            Self::Protected(kind) => write!(f, "{} is protected", kind.name()),
            Self::LineBreak => f.write_str("the value contains a line break"),
            Self::Overlap => f.write_str("the edit overlaps an earlier edit"),
            Self::Unordered => f.write_str("the edit precedes an earlier edit"),
            Self::IdentityChanged => f.write_str("the edit changes or removes an authored ID"),
            Self::RepeatedId => f.write_str("the edit repeats an authored ID"),
            Self::MultipleIds => f.write_str("the edit gives a heading more than one ID"),
            Self::Restructured => f.write_str("the edit changes untouched syntax"),
            Self::Misparsed => f.write_str("the edited syntax parses differently than stated"),
        }
    }
}

impl StructuredError for EditFault {
    purrdf_hash::error_visit! {
        UnknownOccurrence => "unknown-occurrence" {},
        WrongKind(stated, found) => "wrong-kind" {
            "stated" => Code(stated.name()),
            "found" => Code(found.name()),
        },
        LineMismatch => "line-mismatch" {},
        Protected(kind) => "protected" { "kind" => Code(kind.name()) },
        LineBreak => "line-break" {},
        Overlap => "overlap" {},
        Unordered => "unordered" {},
        IdentityChanged => "identity-changed" {},
        RepeatedId => "repeated-id" {},
        MultipleIds => "multiple-ids" {},
        Restructured => "restructured" {},
        Misparsed => "misparsed" {},
    }
}

/// Failure of an occurrence scan or a checked change.
#[derive(Debug)]
pub enum Error {
    /// The allocation account refused growth.
    Storage(StorageError),
    /// A resource and its inclusive maximum.
    Limit(&'static str, usize),
    /// Occurrence and violated constraint.
    Edit(usize, EditFault),
    /// The selected definition excludes a heading.
    Excluded,
    /// The caller interrupted a traversal.
    Cancel,
}
purrdf_lex::variant_from!(Error { Storage(StorageError) });

/// Admission for one source and any reparses of that source.
pub struct Profile<'a> {
    /// Effective byte, node and depth ceilings.
    pub limits: Limits,
    /// Maximum length of an authored or edited product.
    pub product: usize,
    /// Live bytes for the occurrence arena, heading stack and section index.
    pub scratch: usize,
    /// Unicode classes used to recognize the tags of a heading.
    pub tags: &'static TagClasses,
    /// Ordered task words.
    pub tasks: &'a [&'a str],
    /// Charge bytes and occurrences and admit heading levels.
    pub check: &'a dyn Fn(usize, Option<u32>) -> Result<(), Error>,
}

impl fmt::Debug for Profile<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Profile")
            .field("limits", &self.limits)
            .field("tasks", &self.tasks)
            .finish_non_exhaustive()
    }
}

/// One complete occurrence scan.
#[derive(Debug)]
pub struct Document<'a> {
    text: &'a str,
    nodes: Vec<Node>,
}

impl Document<'_> {
    /// The source and the flat occurrences whose byte ranges address it.
    #[must_use]
    pub fn view(&self) -> (&str, &[Node]) {
        (self.text, &self.nodes)
    }
}

/// Scan a source and retain its physical lines and details.
/// # Errors
/// Return the first resource or heading refusal.
pub fn analyze<'a>(text: &'a str, profile: &Profile<'_>) -> Result<Document<'a>, Error> {
    if text.len() > profile.limits.bytes as usize {
        return Err(Error::Limit("bytes", profile.limits.bytes as usize));
    }
    (profile.check)(text.len(), None)?;
    Ok(Document {
        text,
        nodes: scan::parse(text, profile).map_err(|e| match e {
            Error::Storage(StorageError::AdmissionFailed) => {
                Error::Limit("scratch", profile.scratch)
            }
            other => other,
        })?,
    })
}
fn bounded_append(
    out: &mut String,
    part: &str,
    profile: &Profile<'_>,
    memory: &mut Memory<'_, Resident>,
) -> Result<(), Error> {
    let max = (profile.limits.bytes as usize).min(profile.product);
    if part.len() > max.saturating_sub(out.len()) {
        return Err(Error::Limit("bytes", max));
    }
    memory.push_str(out, part)?;
    Ok(())
}

/// Write a new source with one LF after each value.
/// # Errors
/// Refuse line breaks, exhausted resources and changes of line kind.
pub fn author(lines: &[NewLine<'_>], profile: &Profile<'_>) -> Result<String, Error> {
    let mut resident = Resident;
    let mut memory = Memory::new(&mut resident);
    let mut result = String::new();
    for (i, line) in lines.iter().enumerate() {
        (profile.check)(1, None)?;
        if i >= profile.limits.nodes as usize {
            return Err(Error::Limit("nodes", profile.limits.nodes as usize));
        }
        if line.text.contains(['\n', '\r']) {
            return Err(Error::Edit(i, EditFault::LineBreak));
        }
        bounded_append(&mut result, line.text, profile, &mut memory)?;
        bounded_append(&mut result, "\n", profile, &mut memory)?;
    }
    let parsed = analyze(&result, profile)?;
    for (i, (line, node)) in lines
        .iter()
        .zip(parsed.nodes.iter().filter(|n| n.line))
        .enumerate()
    {
        if line.kind != node.kind {
            return Err(Error::Edit(i, EditFault::Misparsed));
        }
    }
    Ok(result)
}
