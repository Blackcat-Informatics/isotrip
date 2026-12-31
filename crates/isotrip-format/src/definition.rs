// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The portable declaration language. Ordered operation uses describe a
//! traversal from the outermost bytes to the innermost values. A writer
//! traverses its selected operations in reverse.

use super::{
    Amounts, Cancellation, Code, Column, DATASET, DOCUMENTS, DatasetBinding, Direction,
    DocumentBinding, EVENTS, EventBinding, IMAGE, ImageBinding, Kind, LINES, LinesBinding, MATRIX,
    MatrixBinding, OCTETS, OUTLINE, OctetsBinding, OutlineBinding, PARTS, PartBinding, Pin,
    Quantity, ROWS, Store, TREE, UNIT, UnitBinding,
};
use super::{canonical, unpack_with};
use isotrip_value::Model;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use thin_rust_sha2::Sha256;

/// Typed boundaries between operations in a storage plan.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Model)]
pub enum Port {
    /// One bounded input extent.
    Bytes,
    /// A schema with ordered column chunks.
    Chunks,
    /// Uncompressed data pages.
    Pages,
    /// Counts and levels with bounded value extents.
    Values,
    /// A schema and its following messages.
    Messages,
    /// Validity, offset and data buffers.
    Buffers,
    /// One decoded cell before row assembly.
    Cell,
    /// Rows of structural cells in traversal order.
    Rows,
    /// UTF-8 text divided into ordered lines.
    Lines,
    /// An ordered tree of occurrences with source ranges.
    Tree,
    /// Rectangular text cells with optional spelling information.
    Matrix,
    /// A source with ordered fields and nested body ranges.
    Parts,
    /// Ordered document spans.
    Outline,
    /// Typed model events of one structured root.
    Events,
    /// One dataset with document-wide blank node scope.
    Dataset,
    /// A checked assignment of roles to named values.
    Record,
    /// The typed values of the fields of one image.
    Image,
    /// One complete unit with its datasets and assets.
    Unit,
}

/// An algorithm identity. Operand values belong to individual uses.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Model)]
pub enum Algorithm {
    /// Require or write an exact prefix.
    Prefix,
    /// Require or write an exact suffix.
    Suffix,
    /// Locate a Compact Thrift footer by its little-endian length.
    CompactFooter,
    /// Traverse contiguous column chunks in row group order.
    UncompressedChunks,
    /// Hybrid runs with lengths inside the page.
    LevelsV1,
    /// Hybrid runs with lengths in the header.
    LevelsV2,
    /// Decode plain scalar values at definition and repetition levels.
    Plain,
    /// Read the V5 schema tables of release 20.0.0 with continuation framing.
    FlatSchema,
    /// Traverse contiguous uncompressed batches to an explicit end.
    Batches,
    /// Terminate a batch stream at a complete message boundary.
    BoundaryEnd,
    /// Resolve validity, offsets and nested buffers.
    Arrays,
    /// Check scalar text or a label in a declared enumeration.
    Text,
    /// Read and write a signed coefficient at an exact scale.
    Decimal,
    /// Convert a UTC count at the declared resolution without rounding.
    Instant,
    /// Distinguish a null list, an empty list and nullable text elements.
    TextList,
    /// Scan or render doubled-quote records.
    Delimited,
    /// Pass a whole extent through unchanged.
    WholeExtent,
    /// Read or write a sequence of compressed members.
    Members,
    /// Continue past the first member of a sequence of members.
    FurtherMembers,
    /// Divide UTF-8 text into lines that keep their separators.
    Lines,
    /// Accept a last line that has no separator.
    FinalLine,
    /// Accept a byte order mark at the start of text.
    LeadingMark,
    /// Traverse ordered scalar, array and object occurrences.
    OrderedValues,
    /// Preserve multiple object members with the same decoded key.
    RepeatedKeys,
    /// Replace the source span of a scalar occurrence.
    ReplaceScalar,
    /// Add a named member at the end of an object.
    InsertMember,
    /// Traverse delimited records of present text.
    TextRecords,
    /// Read record endings other than the canonical separator.
    MixedEndings,
    /// Admit a final record without a line ending.
    LastRecord,
    /// Partition headers and nested body ranges.
    HeaderParts,
    /// Read seven-bit text.
    SevenBitBody,
    /// Read eight-bit text.
    EightBitBody,
    /// Read unchanged binary octets.
    BinaryBody,
    /// Read base64 groups.
    Base64Body,
    /// Read quoted printable text.
    PrintableBody,
    /// Scan section and block spans.
    BlockSpans,
    /// Read a block source for authoring.
    AuthorBlocks,
    /// Mask complete code spans of a decoded scalar.
    MaskCode,
    /// Scan a hierarchy of lines and detail occurrences.
    HeadingLines,
    /// Write a fresh ordered draft.
    DraftLines,
    /// Apply typed changes to a source span.
    ChangeLines,
    /// Read hierarchical table declarations and key assignments.
    TableAssignments,
    /// Read ordered roots with anchors, tags and aliases.
    DocumentStream,
    /// Permit a typed date or time in a table assignment.
    TemporalAssignment,
    /// Permit an integer above the signed range, through the unsigned 64-bit maximum.
    WideAssignment,
    /// Read a reference to an earlier value.
    AliasReference,
    /// Permit another root in a stream.
    NextDocument,
    /// Insert an assignment into a table.
    InsertAssignment,
    /// Insert an entry into a mapping.
    InsertEntry,
    /// Traverse typed scalars, arrays and key-value pairs.
    TypedItems,
    /// Admit a binary scalar distinct from text.
    BinaryScalar,
    /// Traverse expanded names, attributes and content in document order.
    NamedElements,
    /// Preserve a run of text in ordered content.
    OrderedText,
    /// Parse or emit a complete dataset document.
    DatasetText,
    /// A triple term in object position.
    QuotedObject,
    /// A language literal with base direction.
    DirectionTag,
    /// A named graph, including an empty declaration.
    GraphName,
    /// The original source as a separate asset.
    RetainSource,
    /// A caller supplied base for relative references.
    DocumentBase,
    /// Admit a closed record with independently assigned member names.
    ClosedRecord,
    /// Write a closed record under the reply byte ceiling.
    WriteRecord,
    /// Traverse records as objects with unique text member names.
    NamedMembers,
    /// Cut a stream into records at declared boundaries.
    FramedRecords,
    /// Read and write the fields of an image at their declared positions.
    PlacedFields,
    /// Carry the value of a placed field as its declared RDF term.
    FieldTerms,
    /// Verify a directory of records and open the unit that they hold.
    DirectoryRecords,
    /// Verify records that each commit to the one before.
    ChainedRecords,
    /// Verify one payload without records.
    SinglePayload,
    /// Assemble the original asset from a manifest and its parts.
    AssembleParts,
    /// Reconstruct the source bytes of a column encoding.
    RestoreColumns,
    /// Expand one bounded compressed frame.
    ExpandFrame,
    /// Check the canonical tree of a value under its type expression.
    ValueTree,
}

/// Versioned operation interface. Bounds refer to the caller's account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationContract {
    /// Stable algorithm identity in this language edition.
    pub algorithm: Algorithm,
    /// Edition of the operation.
    pub version: u8,
    /// Required outer value.
    pub input: Port,
    /// Guaranteed inner value.
    pub output: Port,
    /// Quantity bounding traversal in addition to byte and work ceilings.
    pub bound: Quantity,
    /// Refusal when an input violates the structural precondition.
    pub refusal: Code,
    /// Optional operation selected by an observed feature of another operation.
    pub extension: Option<(Algorithm, Feature)>,
}

impl OperationContract {
    fn extension_for(&self, steps: &[Algorithm]) -> Option<(Feature, Algorithm)> {
        let (parent, feature) = self.extension?;
        // A standalone envelope keeps the body operations of the directory
        // reader that can open it, never its other envelopes.
        let shared = match steps {
            [Algorithm::ChainedRecords] => matches!(
                feature,
                Feature::MappedAsset | Feature::ColumnAsset | Feature::CompressedBody
            ),
            [Algorithm::SinglePayload] => feature == Feature::CompressedBody,
            _ => false,
        };
        (steps.contains(&parent) || shared).then_some((feature, self.algorithm))
    }
}

impl Algorithm {
    const fn ports(self) -> (Port, Port, Quantity) {
        use Port::{Buffers, Bytes, Chunks, Lines, Messages, Pages, Rows, Values};
        match self {
            Self::Prefix
            | Self::Suffix
            | Self::WholeExtent
            | Self::FramedRecords
            | Self::AssembleParts => (Bytes, Bytes, Quantity::Input),
            Self::PlacedFields => (Bytes, Port::Image, Quantity::Fields),
            Self::FieldTerms => (Port::Image, Port::Image, Quantity::Values),
            Self::DirectoryRecords | Self::ChainedRecords | Self::SinglePayload => {
                (Bytes, Port::Unit, Quantity::Input)
            }
            Self::RestoreColumns => (Bytes, Bytes, Quantity::Cells),
            Self::CompactFooter => (Bytes, Chunks, Quantity::Fields),
            Self::UncompressedChunks => (Chunks, Pages, Quantity::Rows),
            Self::LevelsV1 | Self::LevelsV2 => (Pages, Values, Quantity::Cells),
            Self::Plain => (Values, Rows, Quantity::Cells),
            Self::FlatSchema => (Bytes, Messages, Quantity::Fields),
            Self::Batches => (Messages, Buffers, Quantity::Rows),
            Self::BoundaryEnd => (Messages, Messages, Quantity::Work),
            Self::Arrays => (Buffers, Rows, Quantity::Cells),
            Self::Text | Self::Decimal | Self::Instant | Self::TextList | Self::ValueTree => {
                (Values, Port::Cell, Quantity::Cells)
            }
            Self::ClosedRecord => (Bytes, Port::Record, Quantity::Values),
            Self::WriteRecord => (Port::Record, Bytes, Quantity::Values),
            Self::Delimited => (Bytes, Rows, Quantity::Cells),
            Self::Lines | Self::FinalLine => (Bytes, Lines, Quantity::Rows),
            Self::LeadingMark => (Bytes, Lines, Quantity::Input),
            Self::TextRecords | Self::MixedEndings | Self::LastRecord => {
                (Bytes, Port::Matrix, Quantity::Cells)
            }
            Self::BlockSpans | Self::HeadingLines | Self::AuthorBlocks => {
                (Bytes, Port::Outline, Quantity::Values)
            }
            Self::MaskCode => (Bytes, Bytes, Quantity::Work),
            Self::DraftLines => (Port::Outline, Bytes, Quantity::Product),
            Self::ChangeLines => (Port::Outline, Port::Outline, Quantity::Work),
            Self::HeaderParts => (Bytes, Port::Parts, Quantity::Values),
            Self::ExpandFrame
            | Self::Members
            | Self::FurtherMembers
            | Self::SevenBitBody
            | Self::EightBitBody
            | Self::BinaryBody
            | Self::Base64Body
            | Self::PrintableBody => (Bytes, Bytes, Quantity::Decoded),
            Self::DatasetText
            | Self::QuotedObject
            | Self::DirectionTag
            | Self::GraphName
            | Self::RetainSource
            | Self::DocumentBase => (Bytes, Port::Dataset, Quantity::Quads),
            Self::TypedItems
            | Self::BinaryScalar
            | Self::NamedElements
            | Self::OrderedText
            | Self::NamedMembers => (Bytes, Port::Events, Quantity::Values),
            Self::TableAssignments
            | Self::TemporalAssignment
            | Self::WideAssignment
            | Self::DocumentStream
            | Self::AliasReference
            | Self::NextDocument
            | Self::OrderedValues
            | Self::RepeatedKeys => (Bytes, Port::Tree, Quantity::Values),
            Self::ReplaceScalar
            | Self::InsertMember
            | Self::InsertAssignment
            | Self::InsertEntry => (Port::Tree, Port::Tree, Quantity::Work),
        }
    }

    /// The contract checked against the local implementation before use.
    #[must_use]
    pub const fn contract(self) -> OperationContract {
        let (input, output, bound) = self.ports();
        OperationContract {
            algorithm: self,
            version: 1,
            input,
            output,
            bound,
            refusal: match self {
                Self::ClosedRecord => Code::Schema,
                Self::WriteRecord => Code::Limit,
                _ => Code::Type,
            },
            extension: self.extension(),
        }
    }

    const fn extension(self) -> Option<(Self, Feature)> {
        match self {
            Self::QuotedObject => Some((Self::DatasetText, Feature::TripleTerm)),
            Self::DirectionTag => Some((Self::DatasetText, Feature::LiteralDirection)),
            Self::GraphName => Some((Self::DatasetText, Feature::NamedGraph)),
            Self::RetainSource => Some((Self::DatasetText, Feature::SourceCapture)),
            Self::DocumentBase => Some((Self::DatasetText, Feature::ExternalBase)),
            Self::BinaryScalar => Some((Self::TypedItems, Feature::ByteString)),
            Self::OrderedText => Some((Self::NamedElements, Feature::CharacterRun)),
            Self::BoundaryEnd => Some((Self::Batches, Feature::ImplicitEnd)),
            Self::ChainedRecords => Some((Self::DirectoryRecords, Feature::RecordChain)),
            Self::SinglePayload => Some((Self::DirectoryRecords, Feature::SinglePayload)),
            Self::AssembleParts => Some((Self::DirectoryRecords, Feature::MappedAsset)),
            Self::RestoreColumns => Some((Self::DirectoryRecords, Feature::ColumnAsset)),
            Self::ExpandFrame => Some((Self::DirectoryRecords, Feature::CompressedBody)),
            Self::FurtherMembers => Some((Self::Members, Feature::FurtherMember)),
            Self::FinalLine => Some((Self::Lines, Feature::UnterminatedLine)),
            Self::LeadingMark => Some((Self::Lines, Feature::ByteOrderMark)),
            Self::RepeatedKeys => Some((Self::OrderedValues, Feature::RepeatedKey)),
            Self::TemporalAssignment => Some((Self::TableAssignments, Feature::TemporalValue)),
            Self::WideAssignment => Some((Self::TableAssignments, Feature::WideInteger)),
            Self::AliasReference => Some((Self::DocumentStream, Feature::Alias)),
            Self::InsertAssignment => Some((Self::TableAssignments, Feature::Insertion)),
            Self::InsertEntry => Some((Self::DocumentStream, Feature::Insertion)),
            Self::NextDocument => Some((Self::DocumentStream, Feature::FurtherDocument)),
            Self::MixedEndings => Some((Self::TextRecords, Feature::AlternateEnding)),
            Self::AuthorBlocks => Some((Self::BlockSpans, Feature::Authoring)),
            Self::MaskCode => Some((Self::BlockSpans, Feature::CodeSpans)),
            Self::DraftLines => Some((Self::HeadingLines, Feature::Draft)),
            Self::SevenBitBody => Some((Self::HeaderParts, Feature::SevenBit)),
            Self::EightBitBody => Some((Self::HeaderParts, Feature::EightBit)),
            Self::BinaryBody => Some((Self::HeaderParts, Feature::BinaryTransfer)),
            Self::Base64Body => Some((Self::HeaderParts, Feature::Base64Transfer)),
            Self::PrintableBody => Some((Self::HeaderParts, Feature::PrintableTransfer)),
            Self::LastRecord => Some((Self::TextRecords, Feature::FinalRecord)),
            Self::InsertMember => Some((Self::OrderedValues, Feature::Insertion)),
            _ => None,
        }
    }
}

/// A structural distinction admitted by the declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
pub enum Scalar {
    /// Unicode text.
    Text,
    /// Signed decimal with a declared scale.
    Decimal,
    /// Signed UTC milliseconds.
    Milliseconds,
    /// List of nullable text, with a separately nullable list.
    TextList,
    /// Canonical tree of a value of any other type.
    Tree,
}

impl Scalar {
    /// The place of this type in a set of declared types.
    const fn bit(self) -> u8 {
        match self {
            Self::Text => 1,
            Self::Decimal => 1 << 1,
            Self::Milliseconds => 1 << 2,
            Self::TextList => 1 << 3,
            Self::Tree => 1 << 4,
        }
    }

    /// Operation required for each occurrence of this type.
    #[must_use]
    pub const fn operation(self) -> Algorithm {
        match self {
            Self::Text => Algorithm::Text,
            Self::Decimal => Algorithm::Decimal,
            Self::Milliseconds => Algorithm::Instant,
            Self::TextList => Algorithm::TextList,
            Self::Tree => Algorithm::ValueTree,
        }
    }
}

/// Disposition of an optional bounded member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum Disposition {
    /// Validate the member and use its value.
    Read,
    /// Validate the extent without asserting preservation.
    Skip,
    /// Reject a file containing the member.
    Refuse,
}

/// Representation of the signed coefficient of a scaled value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum DecimalSpelling {
    /// Insert a decimal point at the declared scale.
    Fixed,
    /// Write the integer coefficient directly.
    Coefficient,
}

/// A named spelling of records. Both control characters are single ASCII bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub struct Dialect {
    /// Byte between adjacent fields.
    pub delimiter: u8,
    /// Byte enclosing quoted fields, doubled within them.
    pub quote: u8,
    /// Require CRLF outside quoted fields. Otherwise require LF.
    pub crlf: bool,
    /// Use complete UTC seconds in RFC 3339 form instead of epoch milliseconds.
    pub utc_seconds: bool,
    /// A bare marker for null. With no marker a bare empty field is null.
    pub null: Option<u8>,
    /// Decimal spelling for both reading and writing.
    pub decimal: DecimalSpelling,
    /// Accept an optional leading plus on nonnegative numeric input.
    pub allow_plus: bool,
}

/// Physical scale of a signed UTC epoch count. The model holds milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum Epoch {
    /// One count per millisecond.
    Milliseconds,
    /// One thousand counts per millisecond, with no rounding on admission.
    Microseconds,
}

impl Epoch {
    /// Convert a physical count to model milliseconds.
    /// # Errors
    /// Refuse any submillisecond remainder.
    pub fn read(self, ticks: i64) -> Result<i64, Code> {
        match self {
            Self::Milliseconds => Ok(ticks),
            Self::Microseconds if ticks % 1000 == 0 => Ok(ticks / 1000),
            Self::Microseconds => Err(Code::Type),
        }
    }

    /// Convert model milliseconds to the physical count.
    /// # Errors
    /// Refuse an instant outside the range of a signed physical word.
    pub fn write(self, millis: i64) -> Result<i64, Code> {
        match self {
            Self::Milliseconds => Ok(millis),
            Self::Microseconds => millis.checked_mul(1000).ok_or(Code::Type),
        }
    }
}

/// Signed decimal coefficient width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum Width {
    /// Four little-endian octets.
    I32,
    /// Eight little-endian octets.
    I64,
    /// Sixteen little-endian octets.
    I128,
}

impl Width {
    /// Size of one physical value in bytes.
    #[must_use]
    pub const fn bytes(self) -> u8 {
        match self {
            Self::I32 => 4,
            Self::I64 => 8,
            Self::I128 => 16,
        }
    }
}

/// Wire type of a primitive leaf in the plain page operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum Leaf {
    /// A length followed by its octets.
    ByteArray,
    /// Signed 32-bit little-endian integer.
    I32,
    /// Signed 64-bit little-endian integer.
    I64,
}

/// Exact spellings admitted for an array with UTC instants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum Zone {
    /// UTC.
    Utc,
    /// The IANA name Etc/UTC.
    EtcUtc,
}

impl Zone {
    /// All UTC spellings understood by this edition of the array reader.
    pub const ALL: [Self; 2] = [Self::Utc, Self::EtcUtc];

    /// Zone name in the timestamp metadata.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Utc => "UTC",
            Self::EtcUtc => "Etc/UTC",
        }
    }
}

/// Typed operands of a column page traversal.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct PageLayout {
    /// Matching outer markers that identify a protected footer.
    pub protected_marker: Vec<u8>,
    /// Physical integer representation of a decimal in a plain page.
    pub decimal: Leaf,
    /// Leaf shared by text fields and list elements.
    pub text: Leaf,
    /// Leaf for an epoch count.
    pub instant: Leaf,
    /// Whether the timestamp annotation asserts a UTC instant.
    pub adjusted_to_utc: bool,
    /// Permitted versions of the file metadata.
    pub versions: BTreeSet<u8>,
    /// File metadata version written by the generator.
    pub version: u8,
    /// Root name on output. The root carries no column identity.
    pub root: String,
    /// Name of the repeated group of a three-level list.
    pub repeated: String,
    /// Require, accept or exclude the older annotation alongside each logical type.
    pub legacy: Disposition,
    /// Include the older annotation in generated files.
    pub annotate: bool,
}

/// Optional features that a definition may explicitly exclude.
/// Removing an exclusion never supplies the operation that handles a feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Model)]
pub enum Feature {
    /// Encryption or signing metadata.
    Protected,
    /// External column data.
    External,
    /// Page or column index, including a membership filter.
    Index,
    /// Column-specific key-value annotations.
    ColumnMetadata,
    /// Per-page checksums.
    Checksum,
    /// Dictionary storage.
    Dictionary,
    /// Compression beyond the uncompressed traversal.
    Compression,
    /// Extension types.
    Extension,
    /// A message version before the current layout.
    EarlierVersion,
    /// Big-endian buffers.
    BigEndian,
    /// Schema feature flags.
    SchemaFeatures,
    /// Variadic buffers.
    Variadic,
    /// A value encoding other than the selected plain representation.
    ValueEncoding,
    /// A level encoding other than the selected hybrid runs.
    LevelEncoding,
    /// Additional octets between consecutive aligned buffers.
    BufferGap,
    /// A variable-length array whose first logical offset is positive.
    OffsetBase,
    /// A complete stream ending on a message boundary without an end marker.
    ImplicitEnd,
    /// A batch of rows with no columns.
    EmptyBatchSchema,
    /// Unreferenced bytes before or between column chunks.
    ChunkGap,
    /// Unreferenced bytes between the last chunk and the footer.
    PagePadding,
    /// A scalar tag outside the available cell operations.
    FieldType,
    /// An unsupported child type or presence in a repeated field.
    ListChild,
    /// A timestamp without an agreed UTC origin.
    TimeZone,
    /// A resolution outside the registered epoch operations.
    TimeResolution,
    /// A physical coefficient other than a registered signed width.
    DecimalStorage,
    /// A member outside the schema operation's annotation vocabulary.
    Annotation,
    /// A page kind outside the registered page operations.
    PageKind,
    /// Column chunks whose physical order differs from their schema order.
    ChunkOrder,
    /// A repeated primitive without a list annotation.
    Repeated,
    /// A length prefix without a continuation marker.
    LegacyFrame,
    /// A decimal whose physical scale is negative.
    NegativeScale,
    /// A complete last record without its line ending.
    FinalRecord,
    /// A decimal whose fractional places exceed the precision of its coefficient.
    ExcessScale,
    /// A table whose columns lack distinct nonempty names.
    FieldIdentity,
    /// A page file with no physical columns.
    EmptyPageSchema,
    /// More than one member in a sequence of members.
    FurtherMember,
    /// A last line without a separator.
    UnterminatedLine,
    /// A byte order mark at the start of text.
    ByteOrderMark,
    /// More than one occurrence of a decoded object name.
    RepeatedKey,
    /// An unpaired surrogate in an object name.
    SurrogateName,
    /// A byte sequence used as typed content.
    ByteString,
    /// A typed date or time with no declared text representation.
    TemporalValue,
    /// A key other than text.
    NonTextKey,
    /// An explicitly present option whose value also spells absence.
    PresentNull,
    /// A variant with a tag that is neither external nor internal.
    OtherTag,
    /// A number outside the finite range.
    NonFiniteNumber,
    /// Add a member to an existing container.
    Insertion,
    /// Delete an occurrence.
    Removal,
    /// Replace an entire container.
    CompositeTarget,
    /// Supply null as the content of an edit.
    NullContent,
    /// An admitted noncanonical line ending on a record.
    AlternateEnding,
    /// A body encoded as seven-bit text.
    SevenBit,
    /// A body encoded as eight-bit text.
    EightBit,
    /// A body encoded as unchanged binary octets.
    BinaryTransfer,
    /// A body encoded as base64 groups.
    Base64Transfer,
    /// A body encoded as quoted printable text.
    PrintableTransfer,
    /// A declaration with no recognized transfer operation.
    UnknownTransfer,
    /// A nested message or multipart body.
    NestedParts,
    /// Read the authoring structure.
    Authoring,
    /// Mask code in a text scalar.
    CodeSpans,
    /// Records that each commit to the one before.
    RecordChain,
    /// One payload without records.
    SinglePayload,
    /// Author fresh lines.
    Draft,
    /// An alias of an earlier occurrence.
    Alias,
    /// More than one document in a stream.
    FurtherDocument,
    /// A collection in a mapping key position.
    CollectionKey,
    /// A value beyond signed 64-bit integer storage.
    WideInteger,
    /// A document whose root is no table.
    NonTableRoot,
    /// A unit or omitted value with no declared spelling.
    NullValue,
    /// A run of text among ordered child elements.
    CharacterRun,
    /// A declaration of a document type.
    DocumentType,
    /// A simple item with no model value.
    SimpleValue,
    /// An optional typed projection onto the selected representation.
    OptionalValue,
    /// A triple term in object position.
    TripleTerm,
    /// A language literal with base direction.
    LiteralDirection,
    /// A named graph, including an empty declaration.
    NamedGraph,
    /// The original source as a separate asset.
    SourceCapture,
    /// A caller supplied base for relative references.
    ExternalBase,
    /// An asset reconstructed from a manifest and its parts.
    MappedAsset,
    /// Columns in a complete asset or in one part of it.
    ColumnAsset,
    /// A compressed record or single payload.
    CompressedBody,
}

impl PageLayout {
    fn validate(&self, binding: &StorageBinding, writing: bool) -> Result<(), Code> {
        // Versioned metadata operations must be available for every declared reader.
        if self.text != Leaf::ByteArray
            || self.instant != Leaf::I64
            || self.decimal == Leaf::ByteArray
            || (!self.adjusted_to_utc && binding.types.contains(&Scalar::Milliseconds))
            || self.versions.iter().any(|&v| v > 2)
        {
            return Err(Code::Capability);
        }
        if self.protected_marker.is_empty()
            || binding.literals.contains(&self.protected_marker)
            || self.root.is_empty()
            || self.repeated.is_empty()
            || self.versions.is_empty()
            || self.versions.contains(&0)
        {
            return Err(Code::Schema);
        }
        if writing
            && (!self.versions.contains(&self.version)
                || matches!(
                    (self.legacy, self.annotate),
                    (Disposition::Refuse, true) | (Disposition::Read, false)
                ))
        {
            return Err(Code::Conflict);
        }
        Ok(())
    }
}

/// A complete storage binding with distinct read and generation choices.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct StorageBinding {
    /// Ordered traversal. An empty sequence withdraws this direction.
    pub read: Vec<Algorithm>,
    /// Outer to inner operations for one generated representation.
    pub write: Vec<Algorithm>,
    /// Literal operands of the initial envelope operations in traversal order.
    pub literals: Vec<Vec<u8>>,
    /// Signed coefficient width of a native array or embedded schema.
    pub array_decimal: Width,
    /// Time unit in native storage.
    pub epoch: Epoch,
    /// Exact UTC spelling of array fields and embedded array schemas.
    pub zone: Zone,
    /// Page metadata and rendering operands for a page traversal.
    pub pages: Option<PageLayout>,
    /// Child name of a nullable text list, including any embedded schema.
    pub element: String,
    /// Features refused by the publisher before consulting the receiver.
    pub exclusions: BTreeSet<Feature>,
    /// Allowed structural column types.
    pub types: BTreeSet<Scalar>,
    /// Allow a nullable column.
    pub nullable: bool,
    /// Decimal coefficient precision. Every coefficient must fit a signed cell.
    pub precision: u8,
    /// Rows per generated group or batch. None emits one nonempty group.
    pub group_rows: Option<u32>,
    /// Treatment of the optional embedded schema.
    pub embedded: Disposition,
    /// Treatment of unrecognized key-value metadata.
    pub metadata: Disposition,
    /// Controls for the record scanner and writer.
    pub dialect: Option<Dialect>,
}

/// Accepted structural extent committed by the identity of an ordered cover.
/// A receiver may lower its own ceilings without changing this identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub struct TreeExtent {
    /// Source octets.
    pub max_source_bytes: u64,
    /// Value occurrences, including the root.
    pub max_values: u32,
    /// Simultaneously open containers.
    pub max_depth: u16,
    /// Aggregate decoded path bytes.
    pub max_pointer_bytes: u64,
}

impl TreeExtent {
    /// The extent committed by the installed ordered tree cover.
    /// # Panics
    /// Panics if the installed catalog has no ordered tree.
    #[must_use]
    pub fn standard() -> Self {
        super::tree_definition().1.extent
    }
}

/// Traversals of an ordered tree. Empty chains withdraw individual directions.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct TreeBinding {
    /// Absolute identifier of the document in a standalone cover.
    pub source: String,
    /// The accepted extent of the source cover.
    pub extent: TreeExtent,
    /// Maximum length of the profile name in the cover identity.
    pub profile_name_bytes: u32,
    /// Source traversal, also required for an edit and for reopening a product.
    pub read: Vec<Algorithm>,
    /// Typed construction in outer to inner order.
    pub write: Vec<Algorithm>,
    /// Source traversal followed by the change operation.
    pub edit: Vec<Algorithm>,
    /// Features that the definition refuses even if the receiver implements them.
    pub exclusions: BTreeSet<Feature>,
}

/// The physical representation of one model. The stored form of a definition
/// writes the member list of the variant that its `model` member names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Storage {
    /// Ordered, typed rows.
    Rows(StorageBinding),
    /// Opaque octets, with or without a sequence of compressed members.
    Octets(OctetsBinding),
    /// UTF-8 text as ordered lines.
    Lines(LinesBinding),
    /// An ordered tree with independently selected edit operations.
    Tree(TreeBinding),
    /// Rectangular text with quoting and line endings.
    Matrix(MatrixBinding),
    /// Ordered headers, nested parts and transfer encodings.
    Parts(PartBinding),
    /// Section spans with exact source coverage.
    Outline(OutlineBinding),
    /// Document trees with their original spelling.
    Documents(DocumentBinding),
    /// Typed event mappings without a spelling cover.
    Events(EventBinding),
    /// A native dataset document.
    Dataset(DatasetBinding),
    /// A fixed image with a field at each pinned position.
    Image(ImageBinding),
    /// One complete unit in an envelope.
    Unit(UnitBinding),
}

impl Storage {
    /// The identity of the model that this variant represents.
    #[must_use]
    pub const fn model(&self) -> &'static str {
        match self {
            Self::Rows(_) => ROWS,
            Self::Octets(_) => OCTETS,
            Self::Lines(_) => LINES,
            Self::Tree(_) => TREE,
            Self::Matrix(_) => MATRIX,
            Self::Parts(_) => PARTS,
            Self::Outline(_) => OUTLINE,
            Self::Documents(_) => DOCUMENTS,
            Self::Dataset(_) => DATASET,
            Self::Events(_) => EVENTS,
            Self::Image(_) => IMAGE,
            Self::Unit(_) => UNIT,
        }
    }

    /// Ordered traversal of a reader. An empty sequence withdraws the direction.
    #[must_use]
    pub fn read(&self) -> &[Algorithm] {
        match self {
            Self::Rows(binding) => &binding.read,
            Self::Octets(binding) => &binding.read,
            Self::Lines(binding) => &binding.read,
            Self::Tree(binding) => &binding.read,
            Self::Matrix(binding) => &binding.read,
            Self::Parts(binding) => &binding.read,
            Self::Outline(binding) => &binding.read,
            Self::Documents(binding) => &binding.read,
            Self::Dataset(binding) => &binding.read,
            Self::Events(binding) => &binding.read,
            Self::Image(binding) => &binding.read,
            Self::Unit(binding) => &binding.read,
        }
    }

    /// Outer to inner operations of a writer. An empty sequence withdraws the direction.
    #[must_use]
    pub fn write(&self) -> &[Algorithm] {
        match self {
            Self::Rows(binding) => &binding.write,
            Self::Octets(binding) => &binding.write,
            Self::Lines(binding) => &binding.write,
            Self::Tree(binding) => &binding.write,
            Self::Matrix(binding) => &binding.write,
            Self::Parts(binding) => &binding.write,
            Self::Outline(binding) => &binding.write,
            Self::Documents(binding) => &binding.write,
            Self::Dataset(binding) => &binding.write,
            Self::Events(binding) => &binding.write,
            Self::Image(binding) => &binding.write,
            Self::Unit(binding) => &binding.write,
        }
    }

    /// Traversal of an editor, empty for a model or definition without edits.
    #[must_use]
    pub fn edit(&self) -> &[Algorithm] {
        match self {
            Self::Tree(binding) => &binding.edit,
            Self::Outline(binding) => &binding.edit,
            Self::Documents(binding) => &binding.edit,
            Self::Dataset(_)
            | Self::Events(_)
            | Self::Image(_)
            | Self::Unit(_)
            | Self::Rows(_)
            | Self::Octets(_)
            | Self::Lines(_)
            | Self::Matrix(_)
            | Self::Parts(_) => &[],
        }
    }

    fn steps(&self, direction: Direction) -> &[Algorithm] {
        match direction {
            Direction::Read => self.read(),
            Direction::Write => self.write(),
            Direction::Edit => self.edit(),
        }
    }

    /// Features that the definition refuses before consulting the receiver.
    #[must_use]
    pub const fn exclusions(&self) -> &BTreeSet<Feature> {
        match self {
            Self::Rows(binding) => &binding.exclusions,
            Self::Octets(binding) => &binding.exclusions,
            Self::Lines(binding) => &binding.exclusions,
            Self::Tree(binding) => &binding.exclusions,
            Self::Matrix(binding) => &binding.exclusions,
            Self::Parts(binding) => &binding.exclusions,
            Self::Outline(binding) => &binding.exclusions,
            Self::Documents(binding) => &binding.exclusions,
            Self::Dataset(binding) => &binding.exclusions,
            Self::Events(binding) => &binding.exclusions,
            Self::Image(binding) => &binding.exclusions,
            Self::Unit(binding) => &binding.exclusions,
        }
    }

    /// Literal operands of the envelope operations. Only the rows model has any.
    #[must_use]
    pub fn literals(&self) -> &[Vec<u8>] {
        match self {
            Self::Rows(binding) => &binding.literals,
            Self::Octets(_)
            | Self::Lines(_)
            | Self::Tree(_)
            | Self::Matrix(_)
            | Self::Parts(_)
            | Self::Dataset(_)
            | Self::Events(_)
            | Self::Image(_)
            | Self::Unit(_)
            | Self::Documents(_)
            | Self::Outline(_) => &[],
        }
    }

    /// The binding of the rows model, or none for another model.
    #[must_use]
    pub const fn rows(&self) -> Option<&StorageBinding> {
        match self {
            Self::Rows(binding) => Some(binding),
            Self::Octets(_)
            | Self::Lines(_)
            | Self::Tree(_)
            | Self::Matrix(_)
            | Self::Parts(_)
            | Self::Dataset(_)
            | Self::Events(_)
            | Self::Image(_)
            | Self::Unit(_)
            | Self::Documents(_)
            | Self::Outline(_) => None,
        }
    }
}

/// Role of a named member of an exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum Role {
    /// File or stream consumed by the traversal.
    Primary,
    /// Additional content needed to read the primary.
    Companion,
    /// Independently pinned schema, dictionary or other input.
    Dependency,
    /// Evidence needed by the inverse.
    Witness,
}

/// Named part. Its size is charged to the receiver's input or product account.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct Part {
    /// Name in the supplied or delivered set.
    pub name: String,
    /// How the traversal uses this part.
    pub role: Role,
}

/// One versioned format artifact, independent of host permissions. The stored
/// form is a record of these members in this order, in which `model` selects the
/// member list of `storage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatSpec {
    /// Declaration language version.
    pub language: u8,
    /// Stable publisher identity.
    pub id: String,
    /// Canonical positive decimal revision.
    pub revision: String,
    /// Edition of the storage specification.
    pub edition: String,
    /// Model identity. It names the variant of `storage`.
    pub model: String,
    /// Required, uniquely named parts in traversal order.
    pub parts: Vec<Part>,
    /// Explicit schema for a source whose bytes do not supply it.
    pub columns: Vec<Column>,
    /// Physical representation and admitted values.
    pub storage: Storage,
}

/// A correspondence between two named fields.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct FieldBinding {
    /// Exact field name in the source schema.
    pub source: String,
    /// Exact field name in the delivered schema.
    pub target: String,
}

/// What to do if an occurrence cannot appear in the primary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum Loss {
    /// Refuse before delivery.
    Refuse,
    /// Retain the occurrence in a separate witness.
    Witness,
}

/// How to return to the source model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Model)]
pub enum Inverse {
    /// Recover every value from the primary alone.
    Intrinsic,
    /// Join omitted cells by original row ordinal.
    Ordinal,
}

/// Directed exchange of two independently pinned definitions.
#[derive(Debug, Clone, PartialEq, Eq, Model)]
pub struct MappingSpec {
    /// Declaration language version.
    pub language: u8,
    /// Stable mapping identity.
    pub id: String,
    /// Canonical positive decimal revision.
    pub revision: String,
    /// Authorized input definition.
    pub source: Pin,
    /// Authorized output definition.
    pub target: Pin,
    /// Ordered selection. An empty selection preserves the input schema.
    pub fields: Vec<FieldBinding>,
    /// Rule for omitted occurrences.
    pub loss: Loss,
    /// Reconstruction rule.
    pub inverse: Inverse,
}

fn identity(id: &str, revision: &str) -> Result<(), Code> {
    if !id.split_once(':').is_some_and(|(scheme, rest)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
            && !rest.is_empty()
    }) || id.chars().any(|c| c.is_control() || c.is_whitespace())
        || id.contains(['<', '>', '"', '{', '}', '|', '\\', '^', '`'])
        || id.split('%').skip(1).any(|tail| {
            !tail
                .as_bytes()
                .first_chunk::<2>()
                .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
        })
        || revision.is_empty()
        || revision.starts_with('0')
        || !revision.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(Code::Schema);
    }
    Ok(())
}

/// Write a deterministic portable artifact and pin the exact bytes.
/// # Errors
/// Reject malformed identities and values outside the portable codec.
pub fn artifact(
    id: &str,
    revision: &str,
    value: &impl isotrip_value::Encode,
) -> Result<(Pin, Vec<u8>), Code> {
    identity(id, revision)?;
    let bytes = canonical(value)?;
    let pin = Pin {
        id: id.to_owned(),
        revision: revision.to_owned(),
        digest: Sha256::digest(&bytes),
    };
    Ok((pin, bytes))
}

pub(crate) fn load<'a, T: isotrip_value::Decode<'a> + isotrip_value::Encode>(
    pin: &Pin,
    store: &'a Store,
    left: &mut Amounts,
    stop: &Cancellation,
) -> Result<T, Code> {
    stop.check().map_err(|_stop| Code::Cancel)?;
    identity(&pin.id, &pin.revision)?;
    let data = store.get(pin).ok_or(Code::Bind)?;
    for (q, n) in [
        (Quantity::Pins, 1),
        (Quantity::DeclarationBytes, data.len()),
        (Quantity::Work, data.len()),
    ] {
        left.spend(q, n).map_err(|_quantity| Code::Limit)?;
    }
    if Sha256::digest(data) != pin.digest {
        return Err(Code::Bind);
    }
    let value: T = unpack_with(data, left, stop).map_err(|code| match code {
        Code::Evidence => Code::Schema,
        other => other,
    })?;
    stop.check().map_err(|_stop| Code::Cancel)?;
    Ok(value)
}

pub(crate) fn load_format(
    pin: &Pin,
    store: &Store,
    left: &mut Amounts,
    stop: &Cancellation,
) -> Result<FormatSpec, Code> {
    let spec: FormatSpec = load(pin, store, left, stop)?;
    left.spend(Quantity::Fields, spec.columns.len())
        .map_err(|_quantity| Code::Limit)?;
    Ok(spec)
}

/// Receiver-supplied set of implemented operations. An empty registry admits none.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    operations: BTreeSet<Algorithm>,
    pub(crate) protocol: Option<Arc<super::RecordPlan<super::ProtocolSpec>>>,
    pub(crate) contract: Option<Arc<super::ContractPlan>>,
    pub(crate) table: Option<Arc<super::RecordPlan<super::TableSpec>>>,
    /// The selected losses of a conversion. Absent for the installed ones.
    pub(crate) losses: Option<Arc<super::RecordPlan<super::LossSpec>>>,
    pub(crate) library: Option<Arc<super::Library>>,
}

impl Registry {
    /// Select locally available algorithms with the language's exact contract.
    #[must_use]
    pub fn new(operations: impl IntoIterator<Item = Algorithm>) -> Self {
        Self {
            operations: operations.into_iter().collect(),
            protocol: None,
            contract: None,
            table: None,
            losses: None,
            library: None,
        }
    }

    /// Withdraw a capability from this host.
    pub fn remove(&mut self, algorithm: Algorithm) {
        self.operations.remove(&algorithm);
    }

    /// Combine the operations that two packages register.
    /// # Errors
    /// Refuse an operation that both registries hold, and duplicate libraries, protocols, contracts or table definitions.
    pub fn join(mut self, other: Self) -> Result<Self, Code> {
        if self.library.is_some() && other.library.is_some()
            || self.protocol.is_some() && other.protocol.is_some()
            || self.contract.is_some() && other.contract.is_some()
            || self.table.is_some() && other.table.is_some()
            || self.losses.is_some() && other.losses.is_some()
        {
            return Err(Code::Conflict);
        }
        if !self.operations.is_disjoint(&other.operations) {
            return Err(Code::Conflict);
        }
        self.operations.extend(other.operations);
        self.library = self.library.or(other.library);
        self.protocol = self.protocol.or(other.protocol);
        self.contract = self.contract.or(other.contract);
        self.table = self.table.or(other.table);
        self.losses = self.losses.or(other.losses);
        Ok(self)
    }

    /// Advertised contracts in stable identity order.
    pub fn contracts(&self) -> impl Iterator<Item = OperationContract> + '_ {
        self.operations.iter().map(|op| op.contract())
    }

    fn traversal(
        &self,
        steps: &[Algorithm],
        literals: &[Vec<u8>],
        writing: bool,
        end: Port,
    ) -> Result<(), Code> {
        let mut port = Port::Bytes;
        let mut operands = literals.iter();
        for (i, op) in steps.iter().enumerate() {
            if !self.operations.contains(op) {
                return Err(Code::Capability);
            }
            let contract = op.contract();
            if matches!(op, Algorithm::Prefix | Algorithm::Suffix)
                && operands.next().is_none_or(Vec::is_empty)
            {
                return Err(Code::Schema);
            }
            if *op == Algorithm::LevelsV2 {
                if writing {
                    return Err(Code::Capability);
                }
                if i > 0 && steps[i - 1] == Algorithm::LevelsV1 {
                    continue;
                }
            }
            // A unit envelope can stand alone as the complete traversal.
            // Its extension contract also permits a directory reader to open it.
            if contract.input != port || (contract.extension.is_some() && end != Port::Unit) {
                return Err(Code::Schema);
            }
            port = contract.output;
        }
        if port != end || operands.next().is_some() {
            return Err(Code::Schema);
        }
        Ok(())
    }

    /// Check the operands of the model beyond the rows model.
    fn other_operands(storage: &Storage, steps: &[Algorithm]) -> Result<(), Code> {
        match storage {
            Storage::Rows(_) => Ok(()),
            Storage::Matrix(binding) => binding.check(),
            Storage::Parts(binding) => binding.check(),
            Storage::Documents(binding) => binding.check(),
            Storage::Dataset(binding) => binding.check(),
            Storage::Events(binding) => binding.check(),
            Storage::Image(binding) => binding.check(),
            Storage::Unit(binding) => binding.check(),
            Storage::Outline(binding) => binding.check(),
            Storage::Tree(binding) => {
                let extent = binding.extent;
                if binding.source.is_empty()
                    || extent.max_values == 0
                    || extent.max_depth == 0
                    || extent.max_source_bytes == 0
                    || extent.max_source_bytes > u64::from(u32::MAX)
                    || extent.max_pointer_bytes == 0
                    || extent.max_pointer_bytes > u64::from(u32::MAX)
                    || binding.profile_name_bytes == 0
                {
                    return Err(Code::Schema);
                }
                Ok(())
            }
            Storage::Octets(binding) => {
                if let Some(members) = binding.members {
                    members.check()?;
                }
                // The operands of a member sequence belong exactly where the
                // chain holds the operation that reads them.
                if binding.members.is_some() == steps.contains(&Algorithm::Members) {
                    Ok(())
                } else {
                    Err(Code::Schema)
                }
            }
            Storage::Lines(binding) => binding.framing.check(),
        }
    }

    fn operands(
        &self,
        binding: &StorageBinding,
        terminal: Algorithm,
        writing: bool,
    ) -> Result<(), Code> {
        if binding
            .types
            .iter()
            .any(|s| !self.operations.contains(&s.operation()))
        {
            return Err(Code::Capability);
        }
        if binding.group_rows == Some(0)
            || (binding.group_rows.is_some() && terminal == Algorithm::Delimited)
        {
            return Err(Code::Schema);
        }
        if (terminal == Algorithm::Plain && binding.embedded == Disposition::Skip)
            || (terminal != Algorithm::Plain && binding.embedded != Disposition::Refuse)
        {
            return Err(Code::Schema);
        }
        if !writing
            && binding.embedded == Disposition::Read
            && !self.operations.contains(&Algorithm::FlatSchema)
        {
            return Err(Code::Capability);
        }
        if (terminal == Algorithm::Plain) != binding.pages.is_some()
            || binding.element.is_empty()
            || (terminal == Algorithm::Delimited && binding.types.contains(&Scalar::TextList))
        {
            return Err(Code::Schema);
        }
        if let Some(layout) = &binding.pages {
            layout.validate(binding, writing)?;
        }
        if binding.types.is_empty()
            || binding.precision == 0
            || binding.metadata == Disposition::Read
        {
            return Err(Code::Schema);
        }
        if 10_i32.checked_pow(u32::from(binding.precision)).is_none() {
            return Err(Code::Capability);
        }
        match (terminal, binding.dialect) {
            (Algorithm::Delimited, Some(d))
                if d.quote != d.delimiter
                    && d.null.is_none_or(|b| {
                        b.is_ascii_graphic() && b != d.quote && b != d.delimiter
                    })
                    && [d.quote, d.delimiter]
                        .iter()
                        .all(|b| b.is_ascii_graphic() || matches!(b, b' ' | b'\t')) =>
            {
                Ok(())
            }
            (Algorithm::Delimited, _) | (_, Some(_)) => Err(Code::Schema),
            _ => Ok(()),
        }
    }

    /// Check the traversal and the operands of the model of a definition in one
    /// direction, and return the operation that ends the traversal.
    fn check_storage(&self, spec: &FormatSpec, direction: Direction) -> Result<Algorithm, Code> {
        let writing = direction == Direction::Write;
        let steps = spec.storage.steps(direction);
        if steps.is_empty() {
            return Err(Code::Capability);
        }
        // The receiver lacks every composition of the lines model but the framing
        // alone, so a compiled plan of that model holds exactly that operation.
        if matches!(spec.storage, Storage::Lines(_)) && steps != [Algorithm::Lines] {
            return Err(Code::Capability);
        }
        let end = match &spec.storage {
            Storage::Rows(_) => Port::Rows,
            Storage::Octets(_) => Port::Bytes,
            Storage::Lines(_) => Port::Lines,
            Storage::Parts(_) if steps == [Algorithm::HeaderParts] => Port::Parts,
            Storage::Matrix(_) if steps == [Algorithm::TextRecords] => Port::Matrix,
            Storage::Outline(binding) if binding.admits(direction, steps) => Port::Outline,
            Storage::Documents(binding) if binding.admits(direction, steps) => Port::Tree,
            Storage::Events(binding) if binding.admits(steps) => Port::Events,
            Storage::Image(binding) if binding.admits(steps) => Port::Image,
            Storage::Unit(_) if matches!(steps, [op] if op.contract().output == Port::Unit) => {
                Port::Unit
            }
            Storage::Dataset(_) if steps == [Algorithm::DatasetText] => Port::Dataset,
            Storage::Dataset(_)
            | Storage::Events(_)
            | Storage::Image(_)
            | Storage::Unit(_)
            | Storage::Documents(_)
            | Storage::Outline(_)
            | Storage::Parts(_)
            | Storage::Matrix(_) => {
                return Err(Code::Capability);
            }
            Storage::Tree(binding) => {
                let scan = [Algorithm::OrderedValues];
                let supported = match direction {
                    Direction::Edit => {
                        binding.read == scan
                            && steps == [Algorithm::OrderedValues, Algorithm::ReplaceScalar]
                    }
                    Direction::Read | Direction::Write => steps == scan,
                };
                if !supported {
                    return Err(Code::Capability);
                }
                Port::Tree
            }
        };
        self.traversal(steps, spec.storage.literals(), writing, end)?;
        let terminal = steps.last().copied().ok_or(Code::Schema)?;
        if let Storage::Rows(binding) = &spec.storage {
            // A chain of rows frames its extent with a prefix and a suffix and
            // changes it in no other way. The receiver lacks the composition
            // of any other operation from bytes to bytes with such a chain.
            if steps.iter().any(|&op| {
                let contract = op.contract();
                contract.input == Port::Bytes
                    && contract.output == Port::Bytes
                    && !matches!(op, Algorithm::Prefix | Algorithm::Suffix)
            }) {
                return Err(Code::Capability);
            }
            self.operands(binding, terminal, writing)?;
        } else {
            // Only the rows model declares a schema.
            if !spec.columns.is_empty() {
                return Err(Code::Schema);
            }
            Self::other_operands(&spec.storage, steps)?;
        }
        Ok(terminal)
    }

    /// Check the requested directions and typed operands before opening a file.
    /// A plan of the lines model holds exactly the framing operation in its
    /// direction. A plan of the rows model holds no operation from bytes to
    /// bytes but its prefix and suffix.
    /// # Errors
    /// Refuse incomplete plans, unsupported operations or invalid parameters.
    /// Refuse a lines chain of any other composition, and a rows chain that
    /// holds an operation of octets, as [`Code::Capability`].
    pub fn compile(
        &self,
        spec: impl Into<Arc<FormatSpec>>,
        direction: super::Direction,
    ) -> Result<Plan, Code> {
        let spec = spec.into();
        if spec.language != 1
            || spec.edition.is_empty()
            || spec.parts.is_empty()
            || spec
                .parts
                .iter()
                .any(|part| part.name.is_empty() || part.name.chars().any(char::is_control))
        {
            return Err(Code::Schema);
        }
        // A model that this language edition does not state is one that the
        // receiver lacks, and the stored member list of its storage is unknown.
        if ![
            ROWS, OCTETS, LINES, TREE, MATRIX, PARTS, OUTLINE, DOCUMENTS, EVENTS, DATASET, IMAGE,
            UNIT,
        ]
        .contains(&spec.model.as_str())
        {
            return Err(Code::Capability);
        }
        // One selects the other: the stored form cannot say both.
        if spec.model != spec.storage.model() {
            return Err(Code::Schema);
        }
        // All current traversals take exactly one primary extent.
        if !matches!(
            spec.parts.as_slice(),
            [Part {
                role: Role::Primary,
                ..
            }]
        ) {
            return Err(Code::Capability);
        }
        let terminal = self.check_storage(&spec, direction)?;
        let steps = spec.storage.steps(direction);
        let (pin, _) = artifact(&spec.id, &spec.revision, spec.as_ref())?;
        let extensions = if direction == Direction::Write {
            BTreeMap::new()
        } else {
            self.contracts()
                .filter_map(|op| op.extension_for(steps))
                .collect()
        };
        let scalars = spec
            .storage
            .rows()
            .into_iter()
            .flat_map(|binding| &binding.types)
            .fold(0, |set, scalar| set | scalar.bit());
        let plan = Plan {
            library: self.library.clone(),
            extensions,
            spec,
            pin,
            direction,
            terminal,
            scalars,
        };
        let mut names = BTreeSet::new();
        for column in plan.columns() {
            if column.name.is_empty() || !names.insert(&column.name) {
                return Err(Code::Schema);
            }
            plan.admit(column)?;
            let precision = plan.binding()?.precision;
            match &column.kind {
                Kind::Enum(_) => return Err(Code::Schema),
                Kind::List if terminal == Algorithm::Delimited => return Err(Code::Capability),
                Kind::Scaled { low, high, .. }
                    if low > high
                        || low.unsigned_abs().max(high.unsigned_abs())
                            >= 10_u32.pow(u32::from(precision)) =>
                {
                    return Err(Code::Schema);
                }
                _ => (),
            }
        }
        Ok(plan)
    }

    /// Load a single independently pinned definition under caller ceilings.
    /// # Errors
    /// Reject unbound bytes, an unavailable direction or exhausted resources.
    pub fn open(
        &self,
        pin: &Pin,
        store: &Store,
        direction: super::Direction,
        mut limits: Amounts,
        stop: &Cancellation,
    ) -> Result<(Plan, Amounts), Code> {
        let spec = load_format(pin, store, &mut limits, stop)?;
        let plan = self.compile(spec, direction)?;
        if plan.pin() != pin {
            return Err(Code::Bind);
        }
        Ok((plan, limits))
    }

    /// Resolve the complete authorized mapping and both physical definitions.
    /// The target must also support reopening the emitted bytes. A mapping
    /// relates the columns of two tables, so both definitions hold the model
    /// of rows.
    /// # Errors
    /// Reject conflicting identities, noncanonical bytes, unavailable capabilities
    /// and exhausted receiver budgets before executing the plan. An endpoint
    /// of a model other than rows is an unavailable capability.
    pub fn resolve(
        &self,
        pin: &Pin,
        store: &Store,
        limits: Amounts,
        stop: &Cancellation,
    ) -> Result<ExchangePlan, Code> {
        use super::Direction::{Read, Write};
        let mut left = limits;
        let mapping: MappingSpec = load(pin, store, &mut left, stop)?;
        if mapping.language != 1
            || mapping.id != pin.id
            || mapping.revision != pin.revision
            || mapping.source.id == pin.id
            || mapping.target.id == pin.id
            || (mapping.source.id == mapping.target.id && mapping.source != mapping.target)
        {
            return Err(Code::Bind);
        }
        if left[Quantity::Path] == 0 {
            return Err(Code::Limit);
        }
        left.spend(Quantity::Edges, 2)
            .map_err(|_quantity| Code::Limit)?;
        left.spend(Quantity::Fields, mapping.fields.len())
            .map_err(|_quantity| Code::Limit)?;
        let source = Arc::new(load_format(&mapping.source, store, &mut left, stop)?);
        let target = if mapping.source == mapping.target {
            Arc::clone(&source)
        } else {
            Arc::new(load_format(&mapping.target, store, &mut left, stop)?)
        };
        let input = self.compile(source, Read)?;
        let output = self.compile(Arc::clone(&target), Write)?;
        let reopen = self.compile(target, Read)?;
        if input.pin != mapping.source || output.pin != mapping.target {
            return Err(Code::Bind);
        }
        input.binding()?;
        output.binding()?;
        if input.terminal == Algorithm::Delimited && input.columns().is_empty() {
            return Err(Code::Capability);
        }
        mapping.check_fields(&output)?;
        output.check_reopen(&reopen)?;
        let forecast = if input.columns().is_empty() {
            None
        } else {
            Some(mapping.select(input.columns(), &output)?)
        };
        Ok(ExchangePlan {
            forecast,
            input,
            output,
            reopen,
            mapping,
            pin: pin.clone(),
            limits: left,
        })
    }
}

/// Immutable checked traversal of a single physical direction.
#[derive(Debug, Clone)]
pub struct Plan {
    pub(crate) library: Option<Arc<super::Library>>,
    extensions: BTreeMap<Feature, Algorithm>,
    spec: Arc<FormatSpec>,
    pin: Pin,
    direction: super::Direction,
    terminal: Algorithm,
    /// The declared `types`, one bit for each.
    scalars: u8,
}

impl Plan {
    /// Require a reader of this exact definition that admits every generated representation.
    /// # Errors
    /// Reject wrong pins, direction, envelope or generation operations. For
    /// the models of octets and of lines, reject a reader whose steps differ
    /// from those of the writer in number or in order.
    pub fn check_reopen(&self, reader: &Self) -> Result<(), Code> {
        if self.direction != super::Direction::Write
            || reader.direction != super::Direction::Read
            || self.pin != reader.pin
            || self.terminal != reader.terminal
            || self.envelope().ne(reader.envelope())
            || !self.reopened_by(reader)
        {
            return Err(Code::Conflict);
        }
        Ok(())
    }

    /// Whether the traversal of the reader takes what the traversal of this
    /// writer generates. A reader of rows holds each step of the writer among
    /// its alternatives. A reader of octets or of lines undoes each step of
    /// the writer, so it holds the same steps in the same order.
    fn reopened_by(&self, reader: &Self) -> bool {
        let (written, read) = (self.storage().write(), reader.storage().read());
        match self.storage() {
            Storage::Rows(_) => written.iter().all(|op| read.contains(op)),
            Storage::Octets(_)
            | Storage::Lines(_)
            | Storage::Tree(_)
            | Storage::Matrix(_)
            | Storage::Dataset(_)
            | Storage::Events(_)
            | Storage::Image(_)
            | Storage::Unit(_)
            | Storage::Documents(_)
            | Storage::Outline(_)
            | Storage::Parts(_) => written == read,
        }
    }

    /// The checked declaration with both direction descriptions.
    #[must_use]
    pub fn definition(&self) -> Arc<FormatSpec> {
        Arc::clone(&self.spec)
    }

    /// Exact definition commitment.
    #[must_use]
    pub const fn pin(&self) -> &Pin {
        &self.pin
    }
    /// Check the direction before consuming any input or emitting output.
    /// # Errors
    /// Refuse a request for the other direction of this definition.
    pub fn require(&self, direction: super::Direction) -> Result<(), Code> {
        if self.direction == direction {
            Ok(())
        } else {
            Err(Code::Capability)
        }
    }
    /// The physical representation of the model of this definition.
    #[must_use]
    pub fn storage(&self) -> &Storage {
        &self.spec.storage
    }
    /// Binding whose operands were checked during compilation.
    /// # Errors
    /// Refuse a plan of a model other than the rows model with [`Code::Capability`].
    pub fn binding(&self) -> Result<&StorageBinding, Code> {
        self.spec.storage.rows().ok_or(Code::Capability)
    }
    /// The admitted interval for a signed coefficient at the given scale.
    /// # Errors
    /// Refuse a negative scale or a scale above the declared precision, and
    /// a plan of a model other than the rows model.
    pub fn decimal(&self, scale: i32) -> Result<Kind, Code> {
        let precision = self.binding()?.precision;
        let scale = u8::try_from(scale).map_err(|_range| Code::Excluded)?;
        if scale > precision {
            return Err(Code::Excluded);
        }
        let high = 10_i32.pow(u32::from(precision)) - 1;
        Ok(Kind::Scaled {
            scale,
            low: -high,
            high,
        })
    }

    /// The chunk length used to generate contiguous groups in row order.
    #[must_use]
    pub fn chunk_size(&self, count: usize) -> usize {
        self.spec
            .storage
            .rows()
            .and_then(|binding| binding.group_rows)
            .map_or(count.max(1), |rows| rows as usize)
    }
    /// Name of the bounded primary part.
    #[must_use]
    pub fn part(&self) -> &str {
        &self.spec.parts[0].name
    }
    /// Declared columns, empty for a schema determined on admission.
    #[must_use]
    pub fn columns(&self) -> &[Column] {
        &self.spec.columns
    }
    /// Value operation for this traversal.
    #[must_use]
    pub const fn terminal(&self) -> Algorithm {
        self.terminal
    }
    /// Literal envelope fragments, in traversal order.
    pub fn envelope(&self) -> impl DoubleEndedIterator<Item = (Algorithm, &[u8])> {
        let storage = &self.spec.storage;
        let ops = storage.steps(self.direction);
        ops.iter()
            .copied()
            .zip(storage.literals().iter().map(Vec::as_slice))
    }

    /// Check that the declaration selects this operation before interpreting a field.
    /// # Errors
    /// Refuse a scalar excluded by the definition, and a plan of a model other
    /// than the rows model.
    pub fn require_scalar(&self, scalar: Scalar) -> Result<(), Code> {
        self.binding()?;
        if self.scalars & scalar.bit() != 0 {
            Ok(())
        } else {
            Err(Code::Excluded)
        }
    }

    /// Resolve an observed feature in the receiver's compiled traversal.
    /// # Errors
    /// An explicit exclusion takes precedence over a missing operation.
    pub fn feature(&self, feature: Feature) -> Result<Algorithm, Code> {
        if self.spec.storage.exclusions().contains(&feature) {
            return Err(Code::Excluded);
        }
        self.extensions
            .get(&feature)
            .copied()
            .ok_or(Code::Capability)
    }

    /// Check a structural column against the declared type and presence rules.
    /// # Errors
    /// Reject excluded types and precision loss, and a plan of a model other
    /// than the rows model.
    pub fn admit(&self, field: &Column) -> Result<(), Code> {
        let b = self.binding()?;
        let scalar = match field.kind {
            Kind::Text | Kind::Enum(_) => Scalar::Text,
            Kind::List => Scalar::TextList,
            Kind::Tree(_) => Scalar::Tree,
            Kind::Utc | Kind::Instant => Scalar::Milliseconds,
            Kind::Scaled { scale, .. } if scale <= b.precision => Scalar::Decimal,
            Kind::Scaled { .. } => return Err(Code::Excluded),
        };
        self.require_scalar(scalar)?;
        if !field.nullable || b.nullable {
            Ok(())
        } else {
            Err(Code::Excluded)
        }
    }
}

/// The three checked directions of one exchange and its remaining budget.
#[derive(Debug, Clone)]
pub struct ExchangePlan {
    forecast: Option<Selection>,
    input: Plan,
    output: Plan,
    reopen: Plan,
    mapping: MappingSpec,
    pin: Pin,
    limits: Amounts,
}

impl ExchangePlan {
    /// Known projection and omitted columns, or none until the source supplies a schema.
    #[must_use]
    pub const fn forecast(&self) -> Option<&Selection> {
        self.forecast.as_ref()
    }

    /// The selected mapping, its pin and remaining receiver budget.
    #[must_use]
    pub const fn mapping(&self) -> (&MappingSpec, &Pin, Amounts) {
        (&self.mapping, &self.pin, self.limits)
    }
    /// Source reader, target writer and independent target reader.
    #[must_use]
    pub const fn directions(&self) -> (&Plan, &Plan, &Plan) {
        (&self.input, &self.output, &self.reopen)
    }
}

/// Exact source ordinals in target order and in residual order.
#[derive(Debug, Clone)]
pub struct Selection {
    /// Source positions in delivered order.
    pub selected: Vec<usize>,
    /// Source positions omitted from the primary.
    pub omitted: Vec<usize>,
    /// Columns in delivered order.
    pub target: Vec<Column>,
}

impl MappingSpec {
    fn check_fields(&self, output: &Plan) -> Result<(), Code> {
        let mut sources = BTreeSet::new();
        let mut targets = BTreeSet::new();
        for field in &self.fields {
            if field.source.is_empty()
                || field.target.is_empty()
                || !sources.insert(&field.source)
                || !targets.insert(&field.target)
            {
                return Err(Code::Conflict);
            }
        }
        if !self.fields.is_empty()
            && !output.columns().is_empty()
            && self
                .fields
                .iter()
                .map(|f| &f.target)
                .ne(output.columns().iter().map(|c| &c.name))
        {
            return Err(Code::Conflict);
        }
        if (self.loss == Loss::Witness) != (self.inverse == Inverse::Ordinal) {
            return Err(Code::Conflict);
        }
        Ok(())
    }

    /// Resolve column identities and compute the loss forecast for this schema.
    /// # Errors
    /// Refuse missing or ambiguous columns, incompatible targets and forbidden losses.
    pub fn select(&self, fields: &[Column], output: &Plan) -> Result<Selection, Code> {
        use std::collections::BTreeMap;
        if fields.is_empty() || self.fields.len() > fields.len() {
            return Err(Code::Schema);
        }
        let mut names = BTreeMap::new();
        for (index, f) in fields.iter().enumerate() {
            if f.name.is_empty() || names.insert(f.name.as_str(), index).is_some() {
                return Err(Code::Conflict);
            }
        }
        let mut target = Vec::new();
        let mut selected = Vec::new();
        let mut targets = BTreeSet::new();
        let mut select = |source: &str, name: &str| -> Result<(), Code> {
            let index = names.remove(source).ok_or(Code::Bind)?;
            if name.is_empty() || !targets.insert(name.to_owned()) {
                return Err(Code::Conflict);
            }
            let mut column = fields[index].clone();
            name.clone_into(&mut column.name);
            if matches!(column.kind, Kind::List) && output.terminal() == Algorithm::Delimited {
                return Err(Code::Capability);
            }
            output.admit(&column)?;
            target.push(column);
            selected.push(index);
            Ok(())
        };
        if self.fields.is_empty() {
            for f in fields {
                select(&f.name, &f.name)?;
            }
        } else {
            for f in &self.fields {
                select(&f.source, &f.target)?;
            }
        }
        let mut omitted: Vec<_> = names.into_values().collect();
        omitted.sort_unstable();
        if !omitted.is_empty() && self.loss == Loss::Refuse {
            return Err(Code::Constraint);
        }
        if !output.columns().is_empty() && output.columns() != target {
            return Err(Code::Conflict);
        }
        Ok(Selection {
            selected,
            omitted,
            target,
        })
    }
}
