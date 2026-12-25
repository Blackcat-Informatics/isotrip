// SPDX-FileCopyrightText: 2026 Blackcat Informatics Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Built-in mappings for maps, sets, tuples, fixed arrays and boxes.
//!
//! Maps keep their keys typed: a key is a model value, and the format adapter
//! decides whether it has a wire representation. A text format that has no
//! spelling for a key of another type refuses that key with a model error at
//! the entry. [`OrderedMap`], [`BTreeMap`] and [`HashMap`] are mapped, and
//! [`BTreeSet`] and [`HashSet`] are mapped as sequences.
//!
//! A map or set is written in ascending key order, which makes its bytes
//! repeatable. A [`HashMap`] or [`HashSet`] sorts a list of references to its
//! entries before it writes them, so its key type needs [`Ord`]. A key or set
//! member read twice is refused at its entry. A map or set that is read keeps
//! the hasher type of its declaration, built with [`Default`]: a program that
//! reads input from outside should keep the randomly seeded hasher of the
//! standard library, as a hasher with a known seed lets input choose
//! colliding keys.
//!
//! [`OrderedMap`] admits its storage before it allocates. The standard maps
//! and sets offer no fallible insertion into a tree, so a [`BTreeMap`] and a
//! [`BTreeSet`] allocate through the global allocator. A [`HashMap`] and a
//! [`HashSet`] reserve each entry first and report a refusal as a storage
//! error. Tuples and arrays refuse input of another arity or length.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, btree_map, hash_map};
use std::fmt;
use std::hash::{BuildHasher, Hash};

use purrdf_lex::allocation::{Memory, OrderedTable, Resident, StorageError};

use crate::record::decode_from_event;
use crate::{
    Compound, Decode, Describe, Description, Encode, Event, ModelError, ModelPath, ReadHint, Shape,
    ValueReader, ValueWriter, read_model_end, read_position,
};

impl<T: Describe + ?Sized> Describe for Box<T> {
    fn describe() -> Description {
        T::describe()
    }
}

impl<T: Encode + ?Sized> Encode for Box<T> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        (**self).encode(path, writer)
    }
}

impl<'de, T: Decode<'de>> Decode<'de> for Box<T> {
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let value = T::decode(path, reader)?;
        Memory::new(&mut Resident)
            .boxed(value)
            .map_err(|cause| ModelError::storage(path, cause))
    }
}

impl<T: Describe, const N: usize> Describe for [T; N] {
    fn describe() -> Description {
        Description {
            name: None,
            shape: Shape::Sequence(T::describe),
        }
    }
}

impl<T: Encode, const N: usize> Encode for [T; N] {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        writer.write(
            path,
            Event::Begin {
                kind: Compound::Sequence,
                members: Some(N),
            },
        )?;
        for (index, value) in self.iter().enumerate() {
            value.encode(&path.index(index), writer)?;
        }
        writer.write(path, Event::End)
    }
}

impl<'de, T: Decode<'de> + Describe, const N: usize> Decode<'de> for [T; N] {
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let Some(Event::Begin {
            kind: Compound::Sequence,
            members,
        }) = reader.read(path, ReadHint::Value(Self::describe().shape))?
        else {
            return Err(ModelError::mismatch(path, "sequence"));
        };
        if let Some(actual) = members
            && actual != N
        {
            return Err(ModelError::detailed(
                path,
                "array of the declared length",
                crate::Detail::Count {
                    declared: N,
                    actual,
                },
            ));
        }
        let mut values = Vec::new();
        // N comes from the destination type, never an unchecked wire length.
        Memory::new(&mut Resident)
            .reserve(&mut values, N)
            .map_err(|cause| ModelError::storage(path, cause))?;
        let mut ended = false;
        for index in 0..N {
            let at = path.index(index);
            let value = read_position(&mut ended, &at, reader, T::describe().shape, T::decode)?
                .ok_or_else(|| ModelError::mismatch(&at, "array member"))?;
            values.push(value);
        }
        read_model_end(&path.index(N), reader)?;
        values
            .try_into()
            .map_err(|_invalid| ModelError::mismatch(path, "array of the declared length"))
    }
}

fn tuple_member<'de, T: Decode<'de> + Describe>(
    ended: &mut bool,
    path: &ModelPath<'_>,
    reader: &mut dyn ValueReader<'de>,
) -> Result<T, ModelError> {
    read_position(ended, path, reader, T::describe().shape, T::decode)?
        .ok_or_else(|| ModelError::mismatch(path, "tuple member"))
}

macro_rules! tuples {
    ($( ($($member:ident $index:tt),+) )+) => {$(
        impl<$($member: Describe),+> Describe for ($($member,)+) {
            fn describe() -> Description {
                Description {
                    name: None,
                    shape: Shape::Tuple(&[$($member::describe),+]),
                }
            }
        }

        impl<$($member: Encode),+> Encode for ($($member,)+) {
            fn encode(
                &self,
                path: &ModelPath<'_>,
                writer: &mut dyn ValueWriter,
            ) -> Result<(), ModelError> {
                writer.write(
                    path,
                    Event::Begin {
                        kind: Compound::Tuple,
                        members: Some([$($index),+].len()),
                    },
                )?;
                $(self.$index.encode(&path.index($index), writer)?;)+
                writer.write(path, Event::End)
            }
        }

        impl<'de, $($member: Decode<'de> + Describe),+> Decode<'de> for ($($member,)+) {
            fn decode(
                path: &ModelPath<'_>,
                reader: &mut dyn ValueReader<'de>,
            ) -> Result<Self, ModelError> {
                let Some(Event::Begin {
                    kind: Compound::Tuple,
                    members,
                }) = reader.read(path, ReadHint::Value(Self::describe().shape))?
                else {
                    return Err(ModelError::mismatch(path, "tuple"));
                };
                if let Some(actual) = members && actual != [$($index),+].len() {
                    return Err(ModelError::detailed(path, "tuple of the declared arity", crate::Detail::Count { declared: [$($index),+].len(), actual }));
                }
                let mut ended = false;
                let value = ($(tuple_member::<$member>(&mut ended, &path.index($index), reader)?,)+);
                read_model_end(path, reader)?;
                Ok(value)
            }
        }
    )+};
}

tuples! {
    (A 0)
    (A 0, B 1)
    (A 0, B 1, C 2)
    (A 0, B 1, C 2, D 3)
    (A 0, B 1, C 2, D 3, E 4)
    (A 0, B 1, C 2, D 3, E 4, F 5)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10)
    (A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11)
}

fn map_description<K: Describe, V: Describe>() -> Description {
    Description {
        name: None,
        shape: Shape::Map {
            key: K::describe,
            value: V::describe,
        },
    }
}

fn encode_entries<'a, K: Encode + 'a, V: Encode + 'a>(
    path: &ModelPath<'_>,
    writer: &mut dyn ValueWriter,
    len: usize,
    entries: impl Iterator<Item = (&'a K, &'a V)>,
) -> Result<(), ModelError> {
    writer.write(
        path,
        Event::Begin {
            kind: Compound::Map,
            members: Some(len),
        },
    )?;
    for (index, (key, value)) in entries.enumerate() {
        let at = path.index(index);
        key.encode(&at, writer)?;
        value.encode(&at, writer)?;
    }
    writer.write(path, Event::End)
}

fn decode_entries<'de, K: Decode<'de> + Describe, V: Decode<'de> + Describe>(
    path: &ModelPath<'_>,
    reader: &mut dyn ValueReader<'de>,
    mut insert: impl FnMut(&ModelPath<'_>, K, V) -> Result<(), ModelError>,
) -> Result<(), ModelError> {
    let Some(Event::Begin {
        kind: Compound::Map,
        members,
    }) = reader.read(path, ReadHint::Value(map_description::<K, V>().shape))?
    else {
        return Err(ModelError::mismatch(path, "map"));
    };
    let mut count = 0_usize;
    loop {
        let at = path.index(count);
        match reader.read(&at, ReadHint::Value(K::describe().shape))? {
            Some(Event::End) => return ModelError::check_count(&at, "map entry", members, count),
            None => return Err(ModelError::mismatch(&at, "map entry")),
            Some(event) => {
                if members == Some(count) {
                    return Err(ModelError::detailed(
                        &at,
                        "end of map",
                        crate::Detail::Excess { declared: count },
                    ));
                }
                let key = decode_from_event(event, &at, reader, "consumed map key", K::decode)?;
                let value = V::decode(&at, reader)?;
                insert(&at, key, value)?;
                count = count
                    .checked_add(1)
                    .ok_or_else(|| ModelError::mismatch(path, "representable map entry count"))?;
            }
        }
    }
}

fn repeated_key(path: &ModelPath<'_>) -> ModelError {
    ModelError::mismatch(path, "map key supplied once")
}

fn refused_storage(path: &ModelPath<'_>) -> ModelError {
    ModelError::storage(path, StorageError::AllocationFailed)
}

/// Write a sequence of members.
pub(crate) fn encode_members<'a, T: Encode + 'a>(
    path: &ModelPath<'_>,
    writer: &mut dyn ValueWriter,
    len: usize,
    members: impl Iterator<Item = &'a T>,
) -> Result<(), ModelError> {
    writer.write(
        path,
        Event::Begin {
            kind: Compound::Sequence,
            members: Some(len),
        },
    )?;
    for (index, value) in members.enumerate() {
        value.encode(&path.index(index), writer)?;
    }
    writer.write(path, Event::End)
}

/// Read a sequence of members, handing each to `insert` with its path.
pub(crate) fn decode_members<'de, T: Decode<'de> + Describe>(
    path: &ModelPath<'_>,
    reader: &mut dyn ValueReader<'de>,
    mut insert: impl FnMut(&ModelPath<'_>, T) -> Result<(), ModelError>,
) -> Result<(), ModelError> {
    let Some(Event::Begin {
        kind: Compound::Sequence,
        members,
    }) = reader.read(path, ReadHint::Value(Shape::Sequence(T::describe)))?
    else {
        return Err(ModelError::mismatch(path, "sequence"));
    };
    let mut count = 0_usize;
    loop {
        let at = path.index(count);
        match reader.read(&at, ReadHint::Value(T::describe().shape))? {
            Some(Event::End) => {
                return ModelError::check_count(&at, "sequence member", members, count);
            }
            None => return Err(ModelError::mismatch(&at, "sequence member")),
            Some(event) => {
                if members == Some(count) {
                    return Err(ModelError::detailed(
                        &at,
                        "end of sequence",
                        crate::Detail::Excess { declared: count },
                    ));
                }
                let value =
                    decode_from_event(event, &at, reader, "consumed sequence member", T::decode)?;
                insert(&at, value)?;
                count = count
                    .checked_add(1)
                    .ok_or_else(|| ModelError::mismatch(path, "representable member count"))?;
            }
        }
    }
}

/// References to the entries of a hashed collection, in ascending key order.
fn sorted<'a, K: Ord + 'a, V: 'a>(
    path: &ModelPath<'_>,
    len: usize,
    entries: impl Iterator<Item = (&'a K, &'a V)>,
) -> Result<Vec<(&'a K, &'a V)>, ModelError> {
    let mut sorted = Vec::new();
    Memory::new(&mut Resident)
        .reserve(&mut sorted, len)
        .map_err(|cause| ModelError::storage(path, cause))?;
    sorted.extend(entries);
    sorted.sort_unstable_by(|left, right| left.0.cmp(right.0));
    Ok(sorted)
}

// Every map has the one description of `OrderedMap`.
impl<K: Describe, V: Describe> Describe for BTreeMap<K, V> {
    fn describe() -> Description {
        OrderedMap::<K, V>::describe()
    }
}

impl<K: Encode, V: Encode> Encode for BTreeMap<K, V> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        encode_entries(path, writer, self.len(), self.iter())
    }
}

impl<'de, K, V> Decode<'de> for BTreeMap<K, V>
where
    K: Decode<'de> + Describe + Ord,
    V: Decode<'de> + Describe,
{
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let mut map = Self::new();
        decode_entries(path, reader, |at, key: K, value: V| match map.entry(key) {
            btree_map::Entry::Occupied(_) => Err(repeated_key(at)),
            btree_map::Entry::Vacant(slot) => {
                slot.insert(value);
                Ok(())
            }
        })?;
        Ok(map)
    }
}

impl<K: Describe, V: Describe, S> Describe for HashMap<K, V, S> {
    fn describe() -> Description {
        BTreeMap::<K, V>::describe()
    }
}

impl<K: Encode + Ord, V: Encode, S> Encode for HashMap<K, V, S> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        let entries = sorted(path, self.len(), self.iter())?;
        encode_entries(path, writer, entries.len(), entries.into_iter())
    }
}

impl<'de, K, V, S> Decode<'de> for HashMap<K, V, S>
where
    K: Decode<'de> + Describe + Eq + Hash,
    V: Decode<'de> + Describe,
    S: BuildHasher + Default,
{
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let mut map = Self::with_hasher(S::default());
        decode_entries(path, reader, |at, key: K, value: V| {
            map.try_reserve(1).map_err(|_invalid| refused_storage(at))?;
            match map.entry(key) {
                hash_map::Entry::Occupied(_) => Err(repeated_key(at)),
                hash_map::Entry::Vacant(slot) => {
                    slot.insert(value);
                    Ok(())
                }
            }
        })?;
        Ok(map)
    }
}

// A set is described as the sequence of its members that `Vec` describes.
impl<T: Describe> Describe for BTreeSet<T> {
    fn describe() -> Description {
        <Vec<T> as Describe>::describe()
    }
}

impl<T: Encode> Encode for BTreeSet<T> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        encode_members(path, writer, self.len(), self.iter())
    }
}

impl<'de, T: Decode<'de> + Describe + Ord> Decode<'de> for BTreeSet<T> {
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let mut set = Self::new();
        decode_members(path, reader, |at, value: T| {
            set.insert(value)
                .then_some(())
                .ok_or_else(|| ModelError::mismatch(at, "set member supplied once"))
        })?;
        Ok(set)
    }
}

impl<T: Describe, S> Describe for HashSet<T, S> {
    fn describe() -> Description {
        BTreeSet::<T>::describe()
    }
}

impl<T: Encode + Ord, S> Encode for HashSet<T, S> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        let members = sorted(path, self.len(), self.iter().map(|member| (member, &())))?;
        encode_members(
            path,
            writer,
            members.len(),
            members.into_iter().map(|(member, ())| member),
        )
    }
}

impl<'de, T, S> Decode<'de> for HashSet<T, S>
where
    T: Decode<'de> + Describe + Eq + Hash,
    S: BuildHasher + Default,
{
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let mut set = Self::with_hasher(S::default());
        decode_members(path, reader, |at, value: T| {
            set.try_reserve(1).map_err(|_invalid| refused_storage(at))?;
            set.insert(value)
                .then_some(())
                .ok_or_else(|| ModelError::mismatch(at, "set member supplied once"))
        })?;
        Ok(set)
    }
}

/// An ordered map whose storage is admitted before it is allocated.
///
/// Entries are kept in key order. The map's storage is resident memory on
/// every path: building, decoding and inserting all admit it as such. An
/// insertion the allocator refuses is a [`ModelError`] with a storage cause and
/// leaves every existing entry unchanged.
pub struct OrderedMap<K, V> {
    table: OrderedTable<K, V>,
}

impl<K, V> Default for OrderedMap<K, V> {
    fn default() -> Self {
        Self {
            table: OrderedTable::default(),
        }
    }
}

impl<K, V> OrderedMap<K, V> {
    /// The number of entries.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.table.len()
    }

    /// Whether the map has no entry.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    /// The entries in ascending key order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&K, &V)> + DoubleEndedIterator {
        self.table.ordered()
    }
}

impl<K: Ord, V> OrderedMap<K, V> {
    /// The value stored under `key`.
    #[must_use]
    pub fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: std::borrow::Borrow<Q>,
    {
        self.table.get_by(|stored| key.cmp(stored.borrow()))
    }

    /// Store `value` under `key`, returning the value it replaces. Storage for
    /// a new key is admitted as resident memory before it is allocated.
    ///
    /// # Errors
    /// Returns a storage error at `path` when the allocator refuses the entry.
    /// The map is unchanged.
    pub fn insert(
        &mut self,
        path: &ModelPath<'_>,
        key: K,
        value: V,
    ) -> Result<Option<V>, ModelError> {
        self.table
            .insert(key, value, &mut Memory::new(&mut Resident))
            .map_err(|cause| ModelError::storage(path, cause))
    }

    /// Build a map from entries in resident storage; a later entry replaces
    /// an earlier one with the same key.
    ///
    /// # Errors
    /// Returns a storage error at `path` when the allocator refuses an entry.
    pub fn from_entries(
        path: &ModelPath<'_>,
        entries: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self, ModelError> {
        let mut map = Self::default();
        for (key, value) in entries {
            map.insert(path, key, value)?;
        }
        Ok(map)
    }

    /// Store a value under a key that must not be present yet.
    fn insert_new(&mut self, path: &ModelPath<'_>, key: K, value: V) -> Result<(), ModelError> {
        let entry = self
            .table
            .prepare_insert(key, &mut Memory::new(&mut Resident), |a, b| {
                Ok::<_, StorageError>(a.cmp(b))
            })
            .map_err(|cause| ModelError::storage(path, cause))?;
        if entry.is_occupied() {
            return Err(repeated_key(path));
        }
        entry.publish(value);
        Ok(())
    }
}

impl<K: fmt::Debug, V: fmt::Debug> fmt::Debug for OrderedMap<K, V> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_map().entries(self.table.ordered()).finish()
    }
}

impl<K: PartialEq, V: PartialEq> PartialEq for OrderedMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.table.ordered().eq(other.table.ordered())
    }
}

impl<K: Eq, V: Eq> Eq for OrderedMap<K, V> {}

impl<K: Describe, V: Describe> Describe for OrderedMap<K, V> {
    fn describe() -> Description {
        map_description::<K, V>()
    }
}

impl<K: Encode, V: Encode> Encode for OrderedMap<K, V> {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        encode_entries(path, writer, self.len(), self.table.ordered())
    }
}

impl<'de, K, V> Decode<'de> for OrderedMap<K, V>
where
    K: Decode<'de> + Describe + Ord,
    V: Decode<'de> + Describe,
{
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let mut map = Self::default();
        decode_entries(path, reader, |at, key: K, value: V| {
            map.insert_new(at, key, value)
        })?;
        Ok(map)
    }
}
