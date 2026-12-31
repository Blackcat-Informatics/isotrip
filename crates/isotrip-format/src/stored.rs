// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The stored form of a definition. It is a record of eight members, and the
//! member `model` selects the member list of the member `storage` that follows
//! it. A derive states a record whose members do not depend on each other, so
//! this record is written by hand under the rules of the derive: the same
//! member names in the same order, with the fields of the selected variant
//! written exactly as the derive writes them.

use super::{
    Code, Column, DATASET, DOCUMENTS, DatasetBinding, DocumentBinding, EVENTS, EventBinding,
    FormatSpec, IMAGE, ImageBinding, LINES, LinesBinding, MATRIX, MatrixBinding, OCTETS, OUTLINE,
    OctetsBinding, OutlineBinding, PARTS, Part, PartBinding, ROWS, Storage, StorageBinding, TREE,
    TreeBinding, UNIT, UnitBinding,
};
use isotrip_value::{
    Compound, Decode, Describe, Description, Encode, EnumTag, Event, FieldDescription, ModelError,
    ModelPath, ReadHint, Shape, ValueReader, ValueWriter, VariantDescription, VariantPayload,
    conversion, read_field, read_record_fields, skip_value, unknown_field,
};
use std::borrow::Cow;

/// The member names in stored order.
const MEMBERS: [&str; 8] = [
    "language", "id", "revision", "edition", "model", "parts", "columns", "storage",
];

fn member<T: Encode + ?Sized>(
    path: &ModelPath<'_>,
    writer: &mut dyn ValueWriter,
    name: &'static str,
    value: &T,
) -> Result<(), ModelError> {
    let at = path.field(name);
    writer.write(&at, Event::Field(Cow::Borrowed(name)))?;
    value.encode(&at, writer)
}

impl Encode for FormatSpec {
    fn encode(&self, path: &ModelPath<'_>, writer: &mut dyn ValueWriter) -> Result<(), ModelError> {
        // The model selects the member list, so a definition that names one
        // model and holds the storage of another has no stored form.
        if self.model != self.storage.model() {
            return Err(conversion(
                path,
                "storage of the model that the definition names",
                Code::Schema,
            ));
        }
        writer.write(
            path,
            Event::Begin {
                kind: Compound::Record,
                members: Some(MEMBERS.len()),
            },
        )?;
        member(path, writer, "language", &self.language)?;
        member(path, writer, "id", &self.id)?;
        member(path, writer, "revision", &self.revision)?;
        member(path, writer, "edition", &self.edition)?;
        member(path, writer, "model", &self.model)?;
        member(path, writer, "parts", &self.parts)?;
        member(path, writer, "columns", &self.columns)?;
        match &self.storage {
            Storage::Rows(binding) => member(path, writer, "storage", binding)?,
            Storage::Octets(binding) => member(path, writer, "storage", binding)?,
            Storage::Lines(binding) => member(path, writer, "storage", binding)?,
            Storage::Tree(binding) => member(path, writer, "storage", binding)?,
            Storage::Matrix(binding) => member(path, writer, "storage", binding)?,
            Storage::Dataset(binding) => member(path, writer, "storage", binding)?,
            Storage::Events(binding) => member(path, writer, "storage", binding)?,
            Storage::Image(binding) => member(path, writer, "storage", binding)?,
            Storage::Unit(binding) => member(path, writer, "storage", binding)?,
            Storage::Documents(binding) => member(path, writer, "storage", binding)?,
            Storage::Outline(binding) => member(path, writer, "storage", binding)?,
            Storage::Parts(binding) => member(path, writer, "storage", binding)?,
        }
        writer.write(path, Event::End)
    }
}

/// The members read so far.
#[derive(Default)]
struct Members {
    language: Option<u8>,
    id: Option<String>,
    revision: Option<String>,
    edition: Option<String>,
    model: Option<String>,
    parts: Option<Vec<Part>>,
    columns: Option<Vec<Column>>,
    storage: Option<Storage>,
}

impl Members {
    fn read(
        &mut self,
        name: &str,
        path: &ModelPath<'_>,
        reader: &mut dyn ValueReader<'_>,
    ) -> Result<(), ModelError> {
        match name {
            "language" => read_field(
                &mut self.language,
                &path.field("language"),
                reader,
                u8::decode,
            ),
            "id" => read_field(&mut self.id, &path.field("id"), reader, String::decode),
            "revision" => read_field(
                &mut self.revision,
                &path.field("revision"),
                reader,
                String::decode,
            ),
            "edition" => read_field(
                &mut self.edition,
                &path.field("edition"),
                reader,
                String::decode,
            ),
            "model" => read_field(
                &mut self.model,
                &path.field("model"),
                reader,
                String::decode,
            ),
            "parts" => read_field(
                &mut self.parts,
                &path.field("parts"),
                reader,
                Vec::<Part>::decode,
            ),
            "columns" => read_field(
                &mut self.columns,
                &path.field("columns"),
                reader,
                Vec::<Column>::decode,
            ),
            "storage" => self.read_storage(&path.field("storage"), reader),
            _ => Err(unknown_field(
                &path.key(name),
                name,
                &|visit: &mut dyn FnMut(&'static str) -> Result<(), ModelError>| {
                    MEMBERS.into_iter().try_for_each(visit)
                },
            )),
        }
    }

    /// Read the member list that the model, which precedes it, selects. A
    /// model that this edition does not state has a member list that nothing
    /// here reads, so it is passed over and refused when the record ends.
    fn read_storage(
        &mut self,
        at: &ModelPath<'_>,
        reader: &mut dyn ValueReader<'_>,
    ) -> Result<(), ModelError> {
        let Some(model) = self.model.as_deref() else {
            return Err(ModelError::mismatch(at, "member model before storage"));
        };
        match model {
            ROWS => read_field(&mut self.storage, at, reader, |path, reader| {
                StorageBinding::decode(path, reader).map(Storage::Rows)
            }),
            OCTETS => read_field(&mut self.storage, at, reader, |path, reader| {
                OctetsBinding::decode(path, reader).map(Storage::Octets)
            }),
            LINES => read_field(&mut self.storage, at, reader, |path, reader| {
                LinesBinding::decode(path, reader).map(Storage::Lines)
            }),
            DATASET => read_field(&mut self.storage, at, reader, |path, reader| {
                DatasetBinding::decode(path, reader).map(Storage::Dataset)
            }),
            EVENTS => read_field(&mut self.storage, at, reader, |path, reader| {
                EventBinding::decode(path, reader).map(Storage::Events)
            }),
            DOCUMENTS => read_field(&mut self.storage, at, reader, |path, reader| {
                DocumentBinding::decode(path, reader).map(Storage::Documents)
            }),
            OUTLINE => read_field(&mut self.storage, at, reader, |path, reader| {
                OutlineBinding::decode(path, reader).map(Storage::Outline)
            }),
            PARTS => read_field(&mut self.storage, at, reader, |path, reader| {
                PartBinding::decode(path, reader).map(Storage::Parts)
            }),
            MATRIX => read_field(&mut self.storage, at, reader, |path, reader| {
                MatrixBinding::decode(path, reader).map(Storage::Matrix)
            }),
            TREE => read_field(&mut self.storage, at, reader, |path, reader| {
                TreeBinding::decode(path, reader).map(Storage::Tree)
            }),
            IMAGE => read_field(&mut self.storage, at, reader, |path, reader| {
                ImageBinding::decode(path, reader).map(Storage::Image)
            }),
            UNIT => read_field(&mut self.storage, at, reader, |path, reader| {
                UnitBinding::decode(path, reader).map(Storage::Unit)
            }),
            _ => skip_value(at, reader),
        }
    }

    fn finish(self, path: &ModelPath<'_>) -> Result<FormatSpec, ModelError> {
        let required =
            |name: &'static str| ModelError::mismatch(&path.field(name), "required model field");
        let model = self.model.ok_or_else(|| required("model"))?;
        // The receiver lacks this model. Say so, and never that it is malformed.
        if ![
            ROWS, OCTETS, LINES, TREE, MATRIX, PARTS, OUTLINE, DOCUMENTS, EVENTS, DATASET, IMAGE,
            UNIT,
        ]
        .contains(&model.as_str())
        {
            return Err(conversion(
                path,
                "model that the receiver implements",
                Code::Capability,
            ));
        }
        Ok(FormatSpec {
            language: self.language.ok_or_else(|| required("language"))?,
            id: self.id.ok_or_else(|| required("id"))?,
            revision: self.revision.ok_or_else(|| required("revision"))?,
            edition: self.edition.ok_or_else(|| required("edition"))?,
            model,
            parts: self.parts.ok_or_else(|| required("parts"))?,
            columns: self.columns.ok_or_else(|| required("columns"))?,
            storage: self.storage.ok_or_else(|| required("storage"))?,
        })
    }
}

impl<'de> Decode<'de> for FormatSpec {
    fn decode(path: &ModelPath<'_>, reader: &mut dyn ValueReader<'de>) -> Result<Self, ModelError> {
        let Some(Event::Begin {
            kind: Compound::Record,
            members,
        }) = reader.read(path, ReadHint::Value(Self::describe().shape))?
        else {
            return Err(ModelError::mismatch(path, "record"));
        };
        let mut read = Members::default();
        read_record_fields(path, reader, members, |name, reader| {
            read.read(name, path, reader)
        })?;
        read.finish(path)
    }
}

/// The alternatives of `storage`. The member `model` selects one of them, and
/// the stored form holds the members of that alternative without a tag.
fn storage_alternatives() -> Description {
    Description {
        name: Some("Storage"),
        shape: Shape::TaggedEnum {
            variants: &[
                VariantDescription {
                    name: "Rows",
                    payload: VariantPayload::Newtype(StorageBinding::describe),
                },
                VariantDescription {
                    name: "Octets",
                    payload: VariantPayload::Newtype(OctetsBinding::describe),
                },
                VariantDescription {
                    name: "Lines",
                    payload: VariantPayload::Newtype(LinesBinding::describe),
                },
                VariantDescription {
                    name: "Dataset",
                    payload: VariantPayload::Newtype(DatasetBinding::describe),
                },
                VariantDescription {
                    name: "Events",
                    payload: VariantPayload::Newtype(EventBinding::describe),
                },
                VariantDescription {
                    name: "Image",
                    payload: VariantPayload::Newtype(ImageBinding::describe),
                },
                VariantDescription {
                    name: "Unit",
                    payload: VariantPayload::Newtype(UnitBinding::describe),
                },
                VariantDescription {
                    name: "Documents",
                    payload: VariantPayload::Newtype(DocumentBinding::describe),
                },
                VariantDescription {
                    name: "Outline",
                    payload: VariantPayload::Newtype(OutlineBinding::describe),
                },
                VariantDescription {
                    name: "Parts",
                    payload: VariantPayload::Newtype(PartBinding::describe),
                },
                VariantDescription {
                    name: "Matrix",
                    payload: VariantPayload::Newtype(MatrixBinding::describe),
                },
                VariantDescription {
                    name: "Tree",
                    payload: VariantPayload::Newtype(TreeBinding::describe),
                },
            ],
            aliases: &[],
            tag: EnumTag::Untagged,
        },
    }
}

impl Describe for FormatSpec {
    fn describe() -> Description {
        Description {
            name: Some("FormatSpec"),
            shape: Shape::Record(&[
                FieldDescription {
                    name: "language",
                    value: u8::describe,
                },
                FieldDescription {
                    name: "id",
                    value: String::describe,
                },
                FieldDescription {
                    name: "revision",
                    value: String::describe,
                },
                FieldDescription {
                    name: "edition",
                    value: String::describe,
                },
                FieldDescription {
                    name: "model",
                    value: String::describe,
                },
                FieldDescription {
                    name: "parts",
                    value: Vec::<Part>::describe,
                },
                FieldDescription {
                    name: "columns",
                    value: Vec::<Column>::describe,
                },
                FieldDescription {
                    name: "storage",
                    value: storage_alternatives,
                },
            ]),
        }
    }
}
