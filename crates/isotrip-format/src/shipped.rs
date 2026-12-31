// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Load registrations and their exact publications under local authority.
use super::{
    Algorithm as A, Alias, Amounts, Binding, Cancellation, Catalog, Code, Direction, Disposition,
    FormatSpec, Import, LossSpec, Pin, Quantity, RecordPlan, Registration, Registry, Scalar,
    Storage, StorageBinding, Store, TableSpec,
    definition::{load, load_format},
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

/// Identity of the ordered, typed row model.
pub const ROWS: &str = "https://isotrip.dev/model/ordered-rows/1";

/// Identity of the model of opaque octets.
pub const OCTETS: &str = "https://isotrip.dev/model/opaque-octets/1";

/// Identity of the model of ordered lines of UTF-8 text.
pub const LINES: &str = "https://isotrip.dev/model/ordered-lines/1";

/// Identity of the ordered tree model. Nodes are occurrences, including repeated names.
pub const TREE: &str = "https://isotrip.dev/model/ordered-tree/1";

/// A validated catalog and the referenced storage definitions.
#[derive(Debug, Clone)]
pub struct Library {
    root: Pin,
    carriers: Vec<(Alias, Arc<FormatSpec>)>,
    imports: Vec<Import>,
    projections: BTreeMap<Pin, Arc<FormatSpec>>,
}

impl Library {
    /// Authenticate a catalog and each referenced definition against the supplied
    /// store. Charged resources are shared across the entire catalog.
    /// # Errors
    /// Reject a changed pin, duplicate name or media type, incomplete mapping,
    /// exhausted account or cancellation. A projection onto a definition of
    /// a model other than rows is an unavailable capability.
    pub fn open(
        root: &Pin,
        store: &Store,
        left: &mut Amounts,
        stop: &Cancellation,
    ) -> Result<Self, Code> {
        let catalog: Catalog = load(root, store, left, stop)?;
        if catalog.language != 1 {
            return Err(Code::Schema);
        }
        let mut library = Self {
            root: root.clone(),
            carriers: Vec::new(),
            imports: catalog.imports,
            projections: BTreeMap::new(),
        };
        for entry in catalog.carriers {
            let format = library.storage(&entry.pin, store, left, stop)?;
            let alias = Alias::new(entry)?;
            if library.conflicts(&alias) {
                return Err(Code::Conflict);
            }
            library.carriers.push((alias, format));
        }
        let mut names = BTreeSet::new();
        for import in &library.imports {
            stop.check().map_err(|_stop| Code::Cancel)?;
            if import.name.is_empty()
                || !names.insert(&import.name)
                || import.methods.is_empty()
                || import.methods.iter().enumerate().any(|(i, m)| {
                    import.methods[..i].contains(m)
                        || import.projection.is_some() == (*m == super::Method::Intrinsic)
                })
                || import.roots.len() != if import.projection.is_some() { 1 } else { 2 }
            {
                return Err(Code::Schema);
            }
            if let Some(p) = &import.projection {
                left.spend(Quantity::Fields, p.fields.len())
                    .map_err(|_quantity| Code::Limit)?;
                let mut fields = BTreeSet::new();
                if p.fields.iter().any(|field| {
                    field.predicate.is_empty()
                        || field.column.name.is_empty()
                        || !fields.insert(&field.column.name)
                }) || p.fields.is_empty()
                    || p.residual.is_empty()
                    || p.archive.is_empty()
                    || p.property.is_empty()
                    || p.unit.is_empty()
                {
                    return Err(Code::Schema);
                }
                let spec = library.storage(&p.target, store, left, stop)?;
                if spec.storage.rows().is_none() {
                    return Err(Code::Capability);
                }
                if !spec.columns.is_empty()
                    && !spec.columns.iter().eq(p.fields.iter().map(|f| &f.column))
                {
                    return Err(Code::Bind);
                }
                library.projections.insert(p.target.clone(), spec);
            }
        }
        Ok(library)
    }

    /// Registered physical definitions in publication order.
    pub fn carriers(&self) -> impl Iterator<Item = (&Alias, &Arc<FormatSpec>)> {
        self.carriers.iter().map(|(alias, spec)| (alias, spec))
    }

    /// Registered logical mappings.
    #[must_use]
    pub fn imports(&self) -> &[Import] {
        &self.imports
    }

    /// The named projection layout, if bound by this catalog.
    #[must_use]
    pub fn projection(&self, key: &Pin) -> Option<Arc<FormatSpec>> {
        self.projections.get(key).cloned()
    }

    fn conflicts(&self, alias: &Alias) -> bool {
        self.carriers().any(|(c, _)| {
            c.media == alias.media
                || c.token == alias.token
                || c.recognizes(&alias.name)
                || alias.alternate.as_ref().is_some_and(|n| c.recognizes(n))
        })
    }

    fn cached(&self, pin: &Pin) -> Option<Arc<FormatSpec>> {
        self.carriers()
            .find(|(alias, _)| &alias.pin == pin)
            .map(|(_, spec)| Arc::clone(spec))
            .or_else(|| self.projection(pin))
    }

    fn storage(
        &self,
        pin: &Pin,
        store: &Store,
        left: &mut Amounts,
        stop: &Cancellation,
    ) -> Result<Arc<FormatSpec>, Code> {
        stop.check().map_err(|_stop| Code::Cancel)?;
        if left[Quantity::Path] == 0 {
            return Err(Code::Limit);
        }
        if pin.id == self.root.id {
            return Err(Code::Bind);
        }
        left.spend(Quantity::Edges, 1)
            .map_err(|_quantity| Code::Limit)?;
        // Every reference costs an edge, including a second name for the same pin.
        if let Some(spec) = self.cached(pin) {
            return Ok(spec);
        }
        let spec = load_format(pin, store, left, stop)?;
        if spec.id != pin.id || spec.revision != pin.revision || spec.language != 1 {
            return Err(Code::Bind);
        }
        Ok(Arc::new(spec))
    }
}

/// The catalog, the carrier of the matrix projection, the unit of a table and
/// the losses of a conversion.
type Installed = (
    Library,
    Alias,
    Arc<RecordPlan<TableSpec>>,
    Arc<RecordPlan<LossSpec>>,
);

fn installed() -> Result<Installed, Code> {
    let (bundle, mut budget) = super::portable::distribution()?;
    let library = Library::open(
        &bundle.root,
        &bundle.store,
        &mut budget,
        &Cancellation::default(),
    )?;
    let matrix = library
        .carriers()
        .find(|(alias, _)| alias.name == bundle.matrix)
        .map(|(alias, _)| alias.clone())
        .ok_or(Code::Bind)?;
    let stop = Cancellation::default();
    let table = RecordPlan::open(&bundle.table, &bundle.store, &mut budget, &stop)?;
    let losses = RecordPlan::open(&bundle.losses, &bundle.store, &mut budget, &stop)?;
    Ok((library, matrix, Arc::new(table), Arc::new(losses)))
}

#[expect(
    clippy::expect_used,
    reason = "The embedded distribution is checked during publication and cannot be changed by the caller."
)]
static INSTALLED: LazyLock<Installed> = LazyLock::new(|| {
    installed().expect("INVARIANT: the embedded catalog and its checked definitions are complete")
});

/// The validated catalog distributed with this library.
/// # Panics
/// Panics at first use if the installed distribution is corrupt.
#[must_use]
pub fn catalog() -> &'static Library {
    &INSTALLED.0
}

/// The installed definition of the unit of a table.
pub(super) fn table() -> Arc<RecordPlan<TableSpec>> {
    Arc::clone(&INSTALLED.2)
}

/// The installed definition of the losses of a conversion.
pub(super) fn losses() -> Arc<RecordPlan<LossSpec>> {
    Arc::clone(&INSTALLED.3)
}

/// The local binding of the matrix projection.
#[must_use]
pub fn matrix_binding() -> Alias {
    INSTALLED.1.clone()
}

/// Names and allowed directions from the installed catalog.
pub static BINDINGS: LazyLock<Vec<Binding>> = LazyLock::new(|| Registry::default().bindings());

impl Registry {
    /// Logical names and all declared directions of the definitions of rows
    /// in this receiver. A definition of another model binds no table.
    #[must_use]
    pub fn bindings(&self) -> Vec<Binding> {
        self.carriers()
            .filter(|(_, spec)| spec.storage.rows().is_some())
            .flat_map(|(codec, spec)| {
                [
                    (Direction::Read, spec.storage.read()),
                    (Direction::Write, spec.storage.write()),
                ]
                .into_iter()
                .filter(|(_, operations)| !operations.is_empty())
                .map(move |(direction, _)| Binding {
                    codec: codec.clone(),
                    direction,
                })
            })
            .collect()
    }
}

impl Alias {
    fn new(entry: Registration) -> Result<Self, Code> {
        let valid = |name: &str| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        };
        if !valid(&entry.name)
            || entry
                .alternate
                .as_ref()
                .is_some_and(|n| !valid(n) || n == &entry.name)
            || entry.token.is_empty()
            || !entry.media.contains('/')
            || !entry.media.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Code::Schema);
        }
        Ok(Self {
            registration: Arc::new(entry),
        })
    }

    /// A command alias or the short spelling of the interpretation token.
    #[must_use]
    pub fn recognizes(&self, name: &str) -> bool {
        self.name == name || self.alternate.as_deref() == Some(name)
    }

    /// Resolve a short name in the installed catalog.
    /// # Errors
    /// Refuse names the catalog does not define.
    pub fn lookup(name: &str) -> Result<Self, Code> {
        catalog()
            .carriers()
            .find(|(a, _)| a.recognizes(name))
            .map(|(a, _)| a.clone())
            .ok_or(Code::Bind)
    }
}

/// Return an editable copy of a registered definition.
#[must_use]
pub fn definition(codec: &Alias) -> Option<FormatSpec> {
    catalog()
        .carriers()
        .find(|(key, _)| *key == codec)
        .map(|(_, spec)| spec.as_ref().clone())
}

impl Registry {
    /// Install an independently authorized additional library for this receiver.
    /// # Errors
    /// Reject a conflicting binding or an import with missing carriers. An
    /// import relates tables, so an endpoint of a model other than rows is an
    /// unavailable capability.
    pub fn extend(&mut self, library: Library) -> Result<(), Code> {
        if self.library.is_some()
            || library
                .carriers()
                .any(|(alias, _)| catalog().conflicts(alias))
            || library
                .imports
                .iter()
                .any(|entry| catalog().imports.iter().any(|i| i.name == entry.name))
        {
            return Err(Code::Conflict);
        }
        for name in library.imports.iter().flat_map(|entry| &entry.roots) {
            let (_, spec) = catalog()
                .carriers()
                .chain(library.carriers())
                .find(|(alias, _)| alias.name == *name)
                .ok_or(Code::Conflict)?;
            if spec.storage.rows().is_none() {
                return Err(Code::Capability);
            }
        }
        self.library = Some(Arc::new(library));
        Ok(())
    }
    /// An exact definition already charged to the supplied catalog's account.
    /// Embedded defaults alone do not establish a supplied pin.
    #[must_use]
    pub fn supplied(&self, pin: &Pin) -> Option<Arc<FormatSpec>> {
        self.library.as_ref()?.cached(pin)
    }

    /// All physical registrations in the current receiver.
    pub fn carriers(&self) -> impl Iterator<Item = (&Alias, &Arc<FormatSpec>)> {
        catalog()
            .carriers()
            .chain(self.library.iter().flat_map(|lib| lib.carriers()))
    }
    /// All interpretation mappings and their optional additional catalog pin.
    pub fn imports(&self) -> impl Iterator<Item = (&Import, Option<&Pin>)> {
        catalog().imports().iter().map(|i| (i, None)).chain(
            self.library
                .iter()
                .flat_map(|lib| lib.imports().iter().map(|i| (i, Some(&lib.root)))),
        )
    }
    /// Find a projection declared by a mapping in this receiver.
    #[must_use]
    pub fn projection(&self, pin: &Pin) -> Option<Arc<FormatSpec>> {
        catalog()
            .projection(pin)
            .or_else(|| self.library.as_ref()?.projection(pin))
    }
}
/// A typed record spelling. A mapping can supply an independent projection
/// schema, or the declaration can bind columns for stand-alone reading.
#[must_use]
pub fn records(id: String, dialect: super::Dialect) -> FormatSpec {
    FormatSpec {
        language: 1,
        id,
        revision: "1".into(),
        edition: "doubled-quote-1".into(),
        model: ROWS.into(),
        parts: vec![super::Part {
            name: "primary".into(),
            role: super::Role::Primary,
        }],
        columns: Vec::new(),
        storage: Storage::Rows(StorageBinding {
            read: vec![A::Delimited],
            write: vec![A::Delimited],
            literals: Vec::new(),
            array_decimal: super::Width::I128,
            epoch: super::Epoch::Milliseconds,
            zone: super::Zone::Utc,
            pages: None,
            element: "element".into(),
            exclusions: [super::Feature::FinalRecord].into(),
            types: [Scalar::Text, Scalar::Decimal, Scalar::Milliseconds].into(),
            nullable: true,
            precision: 8,
            group_rows: None,
            embedded: Disposition::Refuse,
            metadata: Disposition::Refuse,
            dialect: Some(dialect),
        }),
    }
}

impl super::Plan {
    /// Require the edition, part layout, envelope and generation traversal
    /// (when present) of a registered alias before applying an interpretation.
    /// # Errors
    /// Refuse an unknown alias or a different physical carrier.
    pub fn check_alias(&self, alias: &Alias) -> Result<(), super::Code> {
        if self.pin() == &alias.pin {
            return Ok(());
        }
        let (_, base) = catalog()
            .carriers()
            .chain(self.library.iter().flat_map(|lib| lib.carriers()))
            .find(|(a, _)| *a == alias)
            .ok_or(Code::Bind)?;
        let spec = self.definition();
        // A reader may narrow page admission, but it must consume each
        // marker at the same end of the carrier as the registered reader.
        let markers = base.storage.literals().len();
        if matches!((&spec.storage,&base.storage),(Storage::Dataset(a),Storage::Dataset(b))
            if a.grammar != b.grammar || a.route != b.route || a.usage != b.usage || a.relative != b.relative || a.graphs != b.graphs)
            || spec.edition != base.edition
            || spec.model != base.model
            || spec.storage.literals() != base.storage.literals()
            || spec
                .storage
                .rows()
                .and_then(|b| b.pages.as_ref())
                .map(|p| &p.protected_marker)
                != base
                    .storage
                    .rows()
                    .and_then(|b| b.pages.as_ref())
                    .map(|p| &p.protected_marker)
            || spec.storage.read().get(..markers) != base.storage.read().get(..markers)
            || (!spec.storage.write().is_empty() && spec.storage.write() != base.storage.write())
            || (!spec.storage.edit().is_empty() && spec.storage.edit() != base.storage.edit())
            || spec.parts != base.parts
            || self.terminal() != *base.storage.read().last().ok_or(super::Code::Bind)?
        {
            return Err(super::Code::Bind);
        }
        Ok(())
    }
}

/// The registration and extent of the installed ordered value traversal.
/// # Panics
/// Panics if the embedded catalog lacks the traversal.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "The publisher verifies the embedded catalog."
)]
pub fn tree_definition() -> (&'static Alias, &'static super::TreeBinding) {
    catalog()
        .carriers()
        .find_map(|(alias, spec)| match &spec.storage {
            Storage::Tree(binding) if binding.read == [A::OrderedValues] => Some((alias, binding)),
            _ => None,
        })
        .expect("the installed catalog contains the ordered tree")
}
