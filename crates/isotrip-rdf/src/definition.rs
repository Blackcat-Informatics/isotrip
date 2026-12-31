// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Read a stored definition from an RDF 1.2 graph.
//!
//! [`read`] walks a graph under the [`Describe`] description of a stored type
//! and supplies the model events that the type's own [`Decode`] implementation
//! reads. No type has a reader of its own here, so the graph and the portable
//! form of a definition have one interpretation. [`accept`] also requires the
//! value to regenerate the committed bytes of the definition.
//!
//! # Names
//!
//! The caller supplies the namespace. Each local name below follows it. A
//! hyphen separates the parts of a name, and a model name that holds a hyphen
//! is refused, so two different terms of one vocabulary never share a name
//! while each type has a name of its own.
//!
//! | Term | Local name | Example |
//! | --- | --- | --- |
//! | Class of a type | `Definition<Type>` | `DefinitionColumn` |
//! | Property of a field | `definition<Type>-<field>` | `definitionColumn-nullable` |
//! | Individual of a variant | `definition<Type>-<Variant>` | `definitionKind-Utc` |
//! | Property that selects a variant with a payload | `definitionVariant` | |
//! | Property of a variant's field | `definition<Type>-<Variant>-<field>` | `definitionKind-Scaled-low` |
//! | Property of a variant's single value | `definition<Type>-<Variant>-payload` | `definitionKind-Enum-payload` |
//!
//! Types, fields and variants have the names of their descriptions, which are
//! the names that the portable form stores.
//!
//! # Graph form
//!
//! - A record is an IRI or a blank node with its class as the only `rdf:type`
//!   and one value for each field.
//! - An optional value that is absent has no triple. Every other field is
//!   mandatory, except one that its type declares with a default.
//! - A variant without a payload is its individual. A variant with one is a
//!   node of the enum's class that names the individual in
//!   `definitionVariant` and carries the payload under the variant's own
//!   properties.
//! - An enum without a tag is the payload of its variant. The model of the
//!   definition selects the variant, and the class of the node must agree.
//! - A sequence or a tuple is an RDF list in stored order. Each cell carries
//!   `rdf:first` and `rdf:rest` alone. A set may list its members in any
//!   order, and none twice.
//! - A sequence of octets is one `xsd:hexBinary` literal.
//! - Text is `xsd:string`, a truth value is `xsd:boolean` and an integer is
//!   `xsd:integer`. Every literal has its canonical spelling.
//!
//! ```turtle
//! [] a :DefinitionColumn ;
//!     :definitionColumn-name "amount" ;
//!     :definitionColumn-nullable true ;
//!     :definitionColumn-kind [
//!         a :DefinitionKind ;
//!         :definitionVariant :definitionKind-Scaled ;
//!         :definitionKind-Scaled-scale 3 ;
//!         :definitionKind-Scaled-low -500 ;
//!         :definitionKind-Scaled-high 500
//!     ] .
//! ```
//!
//! The graph states one definition in the default graph and nothing else. The
//! root is the only node of the requested class. Its IRI has no meaning here:
//! [`read`] ignores it, and [`accept`] compares the value alone. Each node and
//! each list cell is the value of one place, so a shared node, a cycle and a
//! triple that the definition does not use are refused.

use std::borrow::Cow;

use isotrip_format::{Amounts, Cancellation, Code, Quantity, bounded};
use isotrip_value::{
    Compound, Decode, Describe, Description, DescriptionFn, Encode, EnumTag, Event, ModelError,
    ModelPath, ReadHint, RecordMember, Scalar, Shape, ValueReader, VariantDescription,
    VariantPayload, VariantShape,
};
use purrdf_core::{DatasetView, FastSet, GraphMatch, QuadIds, RdfDataset, TermId, TermRef};
use purrdf_iri::vocab::rdf;
use purrdf_lex::allocation::StorageError;
use purrdf_xsd::XsdDatatype;

/// The local name of the property that selects a variant with a payload.
const VARIANT: &str = "definitionVariant";
/// The field name of the single value of a variant.
const PAYLOAD: &str = "payload";
/// Scratch bytes charged for each value and for each row of an opened node.
const VALUE_SCRATCH: usize = 96;
const ROW_SCRATCH: usize = 64;
/// The longest text of a term that a refusal repeats, in characters.
const SHOWN: usize = 256;

/// The names of a definition vocabulary in the namespace of the caller.
#[derive(Clone, Copy, Debug)]
pub struct Vocabulary<'a> {
    namespace: &'a str,
}

impl<'a> Vocabulary<'a> {
    /// Name every term below `namespace`.
    ///
    /// # Errors
    /// Refuse a namespace that is not an absolute IRI ending in `/` or `#`.
    pub fn new(namespace: &'a str) -> Result<Self, Error> {
        if namespace.ends_with(['/', '#']) && matches!(purrdf_iri::is_absolute(namespace), Ok(true))
        {
            Ok(Self { namespace })
        } else {
            Err(Error::refused(Fault::Namespace, shown(namespace)))
        }
    }

    /// The class of the type with this model name.
    #[must_use]
    pub fn class(&self, model: &str) -> String {
        format!("{}Definition{model}", self.namespace)
    }

    /// The property of a field, or the individual of a variant.
    #[must_use]
    pub fn member(&self, model: &str, name: &str) -> String {
        format!("{}definition{model}-{name}", self.namespace)
    }

    /// The property of a field that belongs to one variant.
    #[must_use]
    pub fn variant_member(&self, model: &str, variant: &str, name: &str) -> String {
        format!("{}definition{model}-{variant}-{name}", self.namespace)
    }

    /// The property of the single value of a variant.
    #[must_use]
    pub fn payload(&self, model: &str, variant: &str) -> String {
        self.variant_member(model, variant, PAYLOAD)
    }

    /// The property that selects a variant with a payload.
    #[must_use]
    pub fn variant(&self) -> String {
        format!("{}{VARIANT}", self.namespace)
    }

    fn is_class(&self, iri: &str, model: &str) -> bool {
        self.local(iri)
            .and_then(|name| name.strip_prefix("Definition"))
            == Some(model)
    }

    fn local<'i>(&self, iri: &'i str) -> Option<&'i str> {
        iri.strip_prefix(self.namespace)
    }

    /// The member name that `iri` states for a type, or for one of its variants.
    fn stated<'i>(&self, iri: &'i str, model: &str, variant: Option<&str>) -> Option<&'i str> {
        let name = self.local(iri)?.strip_prefix("definition")?;
        let name = name.strip_prefix(model)?.strip_prefix('-')?;
        match variant {
            Some(variant) => name.strip_prefix(variant)?.strip_prefix('-'),
            None => Some(name),
        }
    }
}

/// Why a graph states no definition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum Fault {
    /// The namespace is not an absolute IRI ending in `/` or `#`.
    Namespace,
    /// No node has the class of the requested type. The term is the class.
    MissingRoot,
    /// More than one node has the class of the requested type.
    FurtherRoot,
    /// The vocabulary of this place has no such term.
    UnknownTerm,
    /// A mandatory property has no value. The term is the property.
    MissingMember,
    /// A property has more than one value.
    RepeatedMember,
    /// The value has another class, term kind, datatype or variant form.
    WrongType,
    /// A literal does not have the canonical spelling of its datatype.
    Literal,
    /// A list has a malformed cell or another length than its tuple.
    List,
    /// A node or a list cell is the value of more than one place, or of itself.
    Shared,
    /// The definition does not use this triple.
    Unused,
    /// The dataset holds a named graph.
    NamedGraph,
    /// The dataset holds a reifier or an annotation.
    Statement,
    /// The stored type refused the value, such as an integer outside its range.
    Value,
    /// The stored type has a shape or a name without a graph form.
    Model,
}

impl Fault {
    const fn reason(self) -> &'static str {
        match self {
            Self::Namespace => "namespace that is not an absolute IRI ending in / or #",
            Self::MissingRoot => "no node of the requested class",
            Self::FurtherRoot => "further node of the requested class",
            Self::UnknownTerm => "term that the vocabulary does not define here",
            Self::MissingMember => "property without its mandatory value",
            Self::RepeatedMember => "property with more than one value",
            Self::WrongType => "value of another type",
            Self::Literal => "literal without its canonical spelling",
            Self::List => "malformed list",
            Self::Shared => "node with more than one place",
            Self::Unused => "triple that the definition does not use",
            Self::NamedGraph => "named graph",
            Self::Statement => "reifier or annotation",
            Self::Value => "value that the stored type refuses",
            Self::Model => "stored type without a graph form",
        }
    }
}

/// A refusal to read a definition. No refusal yields a partial value.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The graph does not state one definition of the requested type.
    Refused {
        /// The rule that the graph breaks.
        fault: Fault,
        /// The offending term, or subject and predicate of an unused triple.
        term: String,
        /// The place in the stored value and the refusal of its type, if the
        /// walk had reached a value.
        at: Option<ModelError>,
    },
    /// The account of the caller has no more of this quantity.
    Limit(Quantity),
    /// The caller cancelled the operation.
    Cancelled,
    /// Working storage was refused.
    Storage(StorageError),
    /// The value has no portable form.
    Encoding(Code),
    /// The value regenerates other bytes than the committed ones.
    Regenerated,
}

impl Error {
    const fn refused(fault: Fault, term: String) -> Self {
        Self::Refused {
            fault,
            term,
            at: None,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused { fault, term, at } => {
                write!(f, "{}: {term}", fault.reason())?;
                match at {
                    Some(at) => write!(f, ", {at}"),
                    None => Ok(()),
                }
            }
            Self::Limit(quantity) => write!(f, "the limit of {quantity:?} is exhausted"),
            Self::Cancelled => f.write_str("the operation was cancelled"),
            Self::Storage(cause) => write!(f, "working storage was refused: {cause}"),
            Self::Encoding(code) => write!(f, "the value has no portable form: {code}"),
            Self::Regenerated => f.write_str("the graph does not regenerate the committed bytes"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Refused { at: Some(at), .. } => std::error::Error::source(at),
            Self::Storage(cause) => Some(cause),
            _ => None,
        }
    }
}

impl From<StorageError> for Error {
    fn from(cause: StorageError) -> Self {
        Self::Storage(cause)
    }
}

/// Read the one definition of type `T` that the dataset states.
///
/// An optional member that the graph omits reads as absent, and a member with
/// a default reads as that default. A forgotten one is therefore no refusal,
/// and this function does not show that a graph is complete. [`accept`] does,
/// against the committed bytes.
///
/// The account is charged one [`Quantity::Quads`] for each triple, one
/// [`Quantity::Values`] for each value and octet, [`Quantity::Text`] for each
/// literal and field name, and [`Quantity::Scratch`] for working storage.
/// [`Quantity::Depth`] bounds the open values and [`Quantity::Digits`] the
/// digits of one integer. Discard the account after a refusal.
///
/// # Errors
/// Refuse a graph outside the form that the module states, an exhausted
/// account and a cancelled operation.
pub fn read<'a, T: Decode<'a> + Describe>(
    data: &'a RdfDataset,
    vocabulary: Vocabulary<'_>,
    left: &mut Amounts,
    stop: &Cancellation,
) -> Result<T, Error> {
    let mut graph = Graph {
        data,
        vocabulary,
        left,
        stop,
        root: None,
        frames: Vec::new(),
        visited: FastSet::default(),
        used: 0,
        last: None,
        failure: None,
    };
    graph.admit()?;
    graph.root = Some((T::describe, graph.find_root(T::describe())?));
    let value = T::decode(&ModelPath::root(), &mut graph);
    // The walk reports its own refusal in full. The model error of the
    // decoder then states only the place.
    match (graph.failure.take(), value) {
        (Some(Error::Refused { fault, term, .. }), Err(at)) => Err(Error::Refused {
            fault,
            term,
            at: Some(at),
        }),
        (Some(failure), _) => Err(failure),
        (None, Err(at)) => match at.kind() {
            isotrip_value::ModelErrorKind::Storage(cause) => Err(Error::Storage(*cause)),
            _ => Err(Error::Refused {
                fault: Fault::Value,
                term: graph.last.map_or_else(String::new, |id| spell(data, id)),
                at: Some(at),
            }),
        },
        (None, Ok(value)) => {
            graph.finish()?;
            Ok(value)
        }
    }
}

/// Read a definition that must regenerate its committed portable bytes.
///
/// The account is charged as by [`read`], and [`Quantity::Product`] for the
/// length of the committed bytes.
///
/// # Errors
/// Refuse as [`read`] does, and refuse a value whose canonical bytes differ.
pub fn accept<'a, T: Decode<'a> + Describe + Encode>(
    data: &'a RdfDataset,
    vocabulary: Vocabulary<'_>,
    committed: &[u8],
    left: &mut Amounts,
    stop: &Cancellation,
) -> Result<T, Error> {
    let value: T = read(data, vocabulary, left, stop)?;
    left.spend(Quantity::Product, committed.len())
        .map_err(Error::Limit)?;
    match bounded(&value, committed.len()) {
        Ok(bytes) if bytes == committed => {}
        // A longer product exceeds the bound, which is the committed length.
        Ok(_) | Err(Code::Limit) => return Err(Error::Regenerated),
        Err(code) => return Err(Error::Encoding(code)),
    }
    stop.check().map_err(|_stop| Error::Cancelled)?;
    Ok(value)
}

/// One declared field of a record or of a variant.
struct Member {
    name: &'static str,
    value: DescriptionFn,
    required: bool,
}

/// A value that the decoder reads next: its description and its term. An
/// absent optional value has no term.
type Place = (DescriptionFn, Option<TermId>);

/// The members of an open list.
enum Items {
    /// Any number of members with one description.
    Each(DescriptionFn),
    /// Exactly these members.
    Fixed(std::slice::Iter<'static, DescriptionFn>),
}

/// An open compound of the walk.
enum Frame<'a> {
    Record {
        node: TermId,
        members: std::vec::IntoIter<(Member, Option<TermId>)>,
        /// The value of the field whose name was read last.
        value: Option<Place>,
    },
    /// A present option or a variant without fields, with at most one value.
    Single(Option<Place>),
    List {
        items: Items,
        cell: TermId,
    },
    Octets(std::slice::Iter<'a, [u8; 2]>),
}

struct Graph<'a, 'c> {
    data: &'a RdfDataset,
    vocabulary: Vocabulary<'c>,
    left: &'c mut Amounts,
    stop: &'c Cancellation,
    root: Option<(DescriptionFn, TermId)>,
    frames: Vec<Frame<'a>>,
    /// Every subject whose triples the walk has read.
    visited: FastSet<TermId>,
    /// The triples of the visited subjects.
    used: usize,
    /// The term that a refusal of the stored type concerns.
    last: Option<TermId>,
    failure: Option<Error>,
}

impl<'a> Graph<'a, '_> {
    /// Charge the dataset and refuse everything outside its default graph.
    fn admit(&mut self) -> Result<(), Error> {
        self.check()?;
        self.spend(Quantity::Quads, self.data.quad_count())?;
        if let Some(graph) = self.data.named_graphs().next() {
            return Err(self.fault(Fault::NamedGraph, graph));
        }
        let statement = self.data.reifiers().map(|(reifier, _)| reifier);
        let annotated = self.data.annotations().map(|(reifier, ..)| reifier);
        if let Some(reifier) = statement.chain(annotated).next() {
            return Err(self.fault(Fault::Statement, reifier));
        }
        Ok(())
    }

    /// Find the one node of the requested class. The scan needs no index, which
    /// the dataset would build outside the account of the caller.
    fn find_root(&self, description: Description) -> Result<TermId, Error> {
        let class = self.vocabulary.class(model_name(description.name)?);
        let missing = || Error::refused(Fault::MissingRoot, format!("<{class}>"));
        let (ty, of) = self
            .data
            .term_id_by_iri(rdf::TYPE)
            .zip(self.data.term_id_by_iri(&class))
            .ok_or_else(missing)?;
        let mut root = None;
        for row in self.data.quads() {
            self.check()?;
            if (row.p, row.o) == (ty, of) && root.replace(row.s).is_some() {
                return Err(self.fault(Fault::FurtherRoot, row.s));
            }
        }
        root.ok_or_else(missing)
    }

    /// Refuse the first triple of a subject that the walk did not reach.
    fn finish(&self) -> Result<(), Error> {
        if self.used == self.data.quad_count() {
            return Ok(());
        }
        for row in self.data.quads() {
            self.check()?;
            if !self.visited.contains(&row.s) {
                let term = format!("{} {}", spell(self.data, row.s), spell(self.data, row.p));
                return Err(Error::refused(Fault::Unused, term));
            }
        }
        Ok(())
    }

    fn check(&self) -> Result<(), Error> {
        self.stop.check().map_err(|_stop| Error::Cancelled)
    }

    fn spend(&mut self, quantity: Quantity, count: usize) -> Result<(), Error> {
        self.left.spend(quantity, count).map_err(Error::Limit)
    }

    fn fault(&self, fault: Fault, term: TermId) -> Error {
        Error::refused(fault, spell(self.data, term))
    }

    fn iri(&self, term: TermId) -> Option<&'a str> {
        match self.data.resolve(term) {
            TermRef::Iri(iri) => Some(iri),
            _ => None,
        }
    }

    fn is(&self, term: TermId, iri: &str) -> bool {
        self.iri(term) == Some(iri)
    }

    /// Read every triple of a node that no other place holds.
    fn open(&mut self, node: TermId) -> Result<Vec<QuadIds>, Error> {
        if !matches!(
            self.data.resolve(node),
            TermRef::Iri(_) | TermRef::Blank { .. }
        ) {
            return Err(self.fault(Fault::WrongType, node));
        }
        if self.visited.contains(&node) {
            return Err(self.fault(Fault::Shared, node));
        }
        self.spend(Quantity::Scratch, ROW_SCRATCH)?;
        self.visited
            .try_reserve(1)
            .map_err(|_refused| StorageError::AllocationFailed)?;
        self.visited.insert(node);
        let mut rows = Vec::new();
        // The dataset has no named graph. A subject in any graph is a range of
        // its sorted rows, and one in the default graph alone needs an index.
        for row in self
            .data
            .quads_for_pattern(Some(node), None, None, GraphMatch::Any)
        {
            self.check()?;
            self.spend(Quantity::Scratch, ROW_SCRATCH)?;
            rows.try_reserve(1)
                .map_err(|_refused| StorageError::AllocationFailed)?;
            rows.push(row);
        }
        self.used += rows.len();
        Ok(rows)
    }

    /// Open a node that must have the class of `model` as its only class, and
    /// return its other triples.
    fn open_class(&mut self, node: TermId, model: &str) -> Result<Vec<QuadIds>, Error> {
        let mut rows = self.open(node)?;
        let mut typed = false;
        for row in rows.iter().filter(|row| self.is(row.p, rdf::TYPE)) {
            let class = self.iri(row.o).unwrap_or_default();
            if !self.vocabulary.is_class(class, model) {
                return Err(self.fault(Fault::WrongType, row.o));
            }
            typed = true;
        }
        if !typed {
            return Err(self.fault(Fault::WrongType, node));
        }
        rows.retain(|row| !self.is(row.p, rdf::TYPE));
        Ok(rows)
    }

    /// Give each declared member its value. The triples that are left state
    /// no other property.
    fn assign(
        &self,
        rows: &[QuadIds],
        declared: Vec<Member>,
        model: &str,
        variant: Option<&str>,
    ) -> Result<Vec<(Member, Option<TermId>)>, Error> {
        let mut members: Vec<_> = declared.into_iter().map(|member| (member, None)).collect();
        for row in rows {
            let name = self
                .iri(row.p)
                .and_then(|iri| self.vocabulary.stated(iri, model, variant));
            let slot = members
                .iter_mut()
                .find(|(member, _)| Some(member.name) == name)
                .ok_or_else(|| self.fault(Fault::UnknownTerm, row.p))?;
            if slot.1.replace(row.o).is_some() {
                return Err(self.fault(Fault::RepeatedMember, row.p));
            }
        }
        for (member, value) in &members {
            if value.is_none()
                && member.required
                && !matches!((member.value)().shape, Shape::Option(_))
            {
                let property = match variant {
                    Some(variant) => self.vocabulary.variant_member(model, variant, member.name),
                    None => self.vocabulary.member(model, member.name),
                };
                return Err(Error::refused(
                    Fault::MissingMember,
                    format!("<{property}>"),
                ));
            }
        }
        // The decoder supplies the default of a member that is absent.
        members.retain(|(member, value)| value.is_some() || member.required);
        Ok(members)
    }

    fn push(&mut self, frame: Frame<'a>) -> Result<(), Error> {
        if self.frames.len() >= self.left[Quantity::Depth] {
            return Err(Error::Limit(Quantity::Depth));
        }
        self.frames
            .try_reserve(1)
            .map_err(|_refused| StorageError::AllocationFailed)?;
        self.frames.push(frame);
        Ok(())
    }

    fn begin(&mut self, kind: Compound<'a>, frame: Frame<'a>) -> Result<Event<'a>, Error> {
        self.push(frame)?;
        Ok(Event::Begin {
            kind,
            members: None,
        })
    }

    /// The next event, or none after the complete root value.
    fn next(&mut self, hint: ReadHint) -> Result<Option<Event<'a>>, Error> {
        self.check()?;
        let Some(frame) = self.frames.last_mut() else {
            return match self.root.take() {
                Some((describe, node)) => self.value((describe, Some(node)), hint).map(Some),
                None => Ok(None),
            };
        };
        let place = match frame {
            Frame::Record {
                node,
                members,
                value,
            } => {
                if value.is_none() {
                    if let Some((member, term)) = members.next() {
                        *value = Some((member.value, term));
                        self.spend(Quantity::Text, member.name.len())?;
                        return Ok(Some(Event::Field(Cow::Borrowed(member.name))));
                    }
                    self.last = Some(*node);
                }
                value.take()
            }
            Frame::Single(value) => value.take(),
            Frame::Octets(digits) => {
                let octet = digits.next().and_then(|&[high, low]| {
                    Some(thin_rust_hex::nibble(high)? * 16 + thin_rust_hex::nibble(low)?)
                });
                if let Some(octet) = octet {
                    return Ok(Some(Event::Scalar(Scalar::Unsigned(octet.into()))));
                }
                None
            }
            Frame::List { cell, .. } => {
                let cell = *cell;
                self.list_item(cell)?
            }
        };
        if let Some(place) = place {
            return self.value(place, hint).map(Some);
        }
        self.frames.pop();
        Ok(Some(Event::End))
    }

    /// Advance the innermost list past `cell`, or report its end.
    fn list_item(&mut self, cell: TermId) -> Result<Option<Place>, Error> {
        let ended = self.is(cell, rdf::NIL);
        let Some(Frame::List { items, .. }) = self.frames.last_mut() else {
            return Ok(None);
        };
        let describe = match items {
            Items::Each(_) if ended => return Ok(None),
            Items::Each(describe) => *describe,
            Items::Fixed(members) => match (members.next(), ended) {
                (None, true) => return Ok(None),
                (Some(describe), false) => *describe,
                _ => return Err(self.fault(Fault::List, cell)),
            },
        };
        let rows = self.open(cell)?;
        let object = |predicate| {
            let mut edges = rows.iter().filter(|row| self.is(row.p, predicate));
            edges.next().filter(|_| edges.next().is_none())
        };
        let (Some(first), Some(rest), 2) = (object(rdf::FIRST), object(rdf::REST), rows.len())
        else {
            return Err(self.fault(Fault::List, cell));
        };
        if let Some(Frame::List { cell, .. }) = self.frames.last_mut() {
            *cell = rest.o;
        }
        Ok(Some((describe, Some(first.o))))
    }

    /// Begin the value of one place.
    fn value(&mut self, (describe, term): Place, hint: ReadHint) -> Result<Event<'a>, Error> {
        self.spend(Quantity::Values, 1)?;
        self.spend(Quantity::Scratch, VALUE_SCRATCH)?;
        // A node that a model passes over keeps its triples unused, which
        // `finish` refuses. A literal or an individual has no triples of its
        // own, so nothing reports one that is passed over.
        if matches!(hint, ReadHint::PassOver) {
            return Ok(Event::Scalar(Scalar::Unit));
        }
        let Description { name, shape } = describe();
        let Some(term) = term else {
            return Ok(Event::Scalar(Scalar::None));
        };
        self.last = Some(term);
        match shape {
            Shape::Option(value) => {
                self.begin(Compound::Some, Frame::Single(Some((value, Some(term)))))
            }
            Shape::Bool => match self.literal(term, XsdDatatype::Boolean)? {
                "true" => Ok(Event::Scalar(Scalar::Bool(true))),
                "false" => Ok(Event::Scalar(Scalar::Bool(false))),
                _ => Err(self.fault(Fault::Literal, term)),
            },
            Shape::Signed(_) | Shape::Unsigned(_) => self.integer(term),
            Shape::Text => {
                let text = self.literal(term, XsdDatatype::String)?;
                Ok(Event::Scalar(Scalar::Text(Cow::Borrowed(text))))
            }
            Shape::Sequence(item) if matches!(item().shape, Shape::Unsigned(u8::BITS)) => {
                self.octets(term)
            }
            Shape::Sequence(item) => self.begin(
                Compound::Sequence,
                Frame::List {
                    items: Items::Each(item),
                    cell: term,
                },
            ),
            Shape::Tuple(members) => self.begin(
                Compound::Tuple,
                Frame::List {
                    items: Items::Fixed(members.iter()),
                    cell: term,
                },
            ),
            Shape::Record(_) | Shape::MappedRecord(_) => {
                let model = model_name(name)?;
                let declared = record(shape).ok_or_else(|| unmapped(name))?;
                let rows = self.open_class(term, model)?;
                let members = self.assign(&rows, declared, model, None)?;
                self.begin(Compound::Record, fields(term, members))
            }
            Shape::Enum(variants) => self.variant(term, model_name(name)?, variants),
            Shape::TaggedEnum {
                variants,
                tag: EnumTag::Untagged,
                ..
            } => {
                let payload = selected(variants, hint).ok_or_else(|| unmapped(name))?;
                self.value((payload, Some(term)), hint)
            }
            _ => Err(unmapped(name)),
        }
    }

    fn variant(
        &mut self,
        term: TermId,
        model: &'static str,
        variants: &'static [VariantDescription],
    ) -> Result<Event<'a>, Error> {
        let individual = |graph: &Self, term| {
            let name = graph.vocabulary.stated(graph.iri(term)?, model, None)?;
            Some(variants.iter().find(|variant| variant.name == name))
        };
        if let Some(variant) = individual(self, term) {
            let variant = variant.ok_or_else(|| self.fault(Fault::UnknownTerm, term))?;
            if !matches!(variant.payload, VariantPayload::Unit) {
                return Err(self.fault(Fault::WrongType, term));
            }
            let kind = selection(variant, VariantShape::Unit)?;
            return self.begin(kind, Frame::Single(None));
        }
        let mut rows = self.open_class(term, model)?;
        let property = self.vocabulary.variant();
        let mut selectors = rows.iter().filter(|row| self.is(row.p, &property));
        let selector = selectors
            .next()
            .ok_or_else(|| Error::refused(Fault::MissingMember, format!("<{property}>")))?;
        if let Some(further) = selectors.next() {
            return Err(self.fault(Fault::RepeatedMember, further.p));
        }
        let variant = individual(self, selector.o)
            .flatten()
            .ok_or_else(|| self.fault(Fault::UnknownTerm, selector.o))?;
        let (shape, declared) = match variant.payload {
            VariantPayload::Unit => return Err(self.fault(Fault::WrongType, selector.o)),
            VariantPayload::Newtype(value) => {
                let payload = Member {
                    name: PAYLOAD,
                    value,
                    required: true,
                };
                (VariantShape::Newtype, Some(vec![payload]))
            }
            VariantPayload::Record(fields) => (VariantShape::Record, record(Shape::Record(fields))),
            VariantPayload::MappedRecord(members) => {
                (VariantShape::Record, record(Shape::MappedRecord(members)))
            }
            _ => (VariantShape::Tuple, None),
        };
        let declared = declared.ok_or_else(|| unmapped(Some(model)))?;
        let kind = selection(variant, shape)?;
        rows.retain(|row| !self.is(row.p, &property));
        let mut members = self.assign(&rows, declared, model, Some(variant.name))?;
        let frame = if shape == VariantShape::Newtype {
            Frame::Single(members.pop().map(|(member, value)| (member.value, value)))
        } else {
            fields(term, members)
        };
        self.begin(kind, frame)
    }

    /// The text of a literal with this datatype, charged before it is read.
    fn literal(&mut self, term: TermId, expected: XsdDatatype) -> Result<&'a str, Error> {
        let TermRef::Literal {
            lexical,
            datatype,
            language: None,
            direction: None,
        } = self.data.resolve(term)
        else {
            return Err(self.fault(Fault::WrongType, term));
        };
        if !self.is(datatype, expected.iri()) {
            return Err(self.fault(Fault::WrongType, term));
        }
        self.spend(Quantity::Text, lexical.len())?;
        Ok(lexical)
    }

    fn integer(&mut self, term: TermId) -> Result<Event<'a>, Error> {
        let lexical = self.literal(term, XsdDatatype::Integer)?;
        let digits = lexical.strip_prefix('-').unwrap_or(lexical);
        let canonical = !digits.is_empty()
            && digits.bytes().all(|digit| digit.is_ascii_digit())
            && (!digits.starts_with('0') || lexical == "0");
        if !canonical {
            return Err(self.fault(Fault::Literal, term));
        }
        if digits.len() > self.left[Quantity::Digits] {
            return Err(Error::Limit(Quantity::Digits));
        }
        // The stored type checks its own range. Only a value wider than every
        // stored integer is refused here.
        let value = match (lexical.parse(), lexical.parse()) {
            (Ok(value), _) => Scalar::Signed(value),
            (_, Ok(value)) => Scalar::Unsigned(value),
            _ => return Err(self.fault(Fault::Value, term)),
        };
        Ok(Event::Scalar(value))
    }

    fn octets(&mut self, term: TermId) -> Result<Event<'a>, Error> {
        let lexical = self.literal(term, XsdDatatype::HexBinary)?;
        let (digits, odd) = lexical.as_bytes().as_chunks::<2>();
        self.spend(Quantity::Values, digits.len())?;
        let canonical = |digit: &u8| digit.is_ascii_hexdigit() && !digit.is_ascii_lowercase();
        if !odd.is_empty() || !lexical.as_bytes().iter().all(canonical) {
            return Err(self.fault(Fault::Literal, term));
        }
        self.begin(Compound::Sequence, Frame::Octets(digits.iter()))
    }
}

impl<'a> ValueReader<'a> for Graph<'a, '_> {
    fn read(
        &mut self,
        path: &ModelPath<'_>,
        hint: ReadHint,
    ) -> Result<Option<Event<'a>>, ModelError> {
        self.next(hint).map_err(|failure| {
            self.failure = Some(failure);
            ModelError::mismatch(path, "value of the definition graph")
        })
    }
}

fn fields<'a>(node: TermId, members: Vec<(Member, Option<TermId>)>) -> Frame<'a> {
    Frame::Record {
        node,
        members: members.into_iter(),
        value: None,
    }
}

fn unmapped(name: Option<&'static str>) -> Error {
    Error::refused(Fault::Model, name.unwrap_or("unnamed type").to_owned())
}

/// A model name that cannot be mistaken for two parts of a term.
fn model_name(name: Option<&'static str>) -> Result<&'static str, Error> {
    name.filter(|name| !name.contains('-'))
        .ok_or_else(|| unmapped(name))
}

fn selection<'a>(variant: &VariantDescription, shape: VariantShape) -> Result<Compound<'a>, Error> {
    Ok(Compound::Variant {
        name: Cow::Borrowed(model_name(Some(variant.name))?),
        ordinal: None,
        shape,
    })
}

/// The members of a record, or none for a shape or a name without a graph form.
fn record(shape: Shape) -> Option<Vec<Member>> {
    let members: Vec<_> = match shape {
        Shape::Record(fields) => fields
            .iter()
            .map(|field| Member {
                name: field.name,
                value: field.value,
                required: true,
            })
            .collect(),
        Shape::MappedRecord(members) => members
            .iter()
            .map(|member| match *member {
                RecordMember::Field {
                    description,
                    required,
                    ..
                } => Some(Member {
                    name: description.name,
                    value: description.value,
                    required,
                }),
                _ => None,
            })
            .collect::<Option<_>>()?,
        _ => return None,
    };
    members
        .iter()
        .all(|member| !member.name.contains('-'))
        .then_some(members)
}

/// The payload of the one variant that the decoder reads next. The decoder
/// asks for a record, and exactly one variant has the members of that record.
fn selected(variants: &'static [VariantDescription], hint: ReadHint) -> Option<DescriptionFn> {
    let wanted = record(hint.shape()?)?;
    let mut matching = variants.iter().filter_map(|variant| {
        let VariantPayload::Newtype(payload) = variant.payload else {
            return None;
        };
        let members = record(payload().shape)?;
        let names = members.iter().map(|member| member.name);
        names
            .eq(wanted.iter().map(|member| member.name))
            .then_some(payload)
    });
    matching.next().filter(|_| matching.next().is_none())
}

fn shown(text: &str) -> String {
    let mut characters = text.chars();
    let mut shown: String = characters.by_ref().take(SHOWN).collect();
    if characters.next().is_some() {
        shown.push('…');
    }
    shown
}

/// A bounded spelling of a term for a refusal.
fn spell(data: &RdfDataset, term: TermId) -> String {
    match data.resolve(term) {
        TermRef::Iri(iri) => format!("<{}>", shown(iri)),
        TermRef::Blank { label, .. } => format!("_:{}", shown(label)),
        TermRef::Literal { lexical, .. } => format!("{:?}", shown(lexical)),
        TermRef::Triple { .. } => "triple term".to_owned(),
    }
}
