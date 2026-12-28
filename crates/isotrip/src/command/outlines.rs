// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Address original occurrences separately from a fresh draft or decoded scalar.
use super::{Code, Context, Failure, Field, Fields, Result, Value, decode, items, string};
use isotrip_format::{Code as Refusal, Direction, OutlineRules, Quantity};
use isotrip_outline::Binding;
use isotrip_outline::heading::{self, Edit, Kind, NewLine};
use thin_rust_sha2::Sha256;

const TAGS: heading::TagClasses = heading::TagClasses::new(purrdf_regex::unicode::CATEGORIES);

fn refused(binding: &Binding, code: Refusal) -> Failure {
    let mut failure = Failure::from(code);
    if code == Refusal::Excluded
        && let Ok(plan) = binding.plan(Direction::Read)
    {
        failure.record = Some(plan.pin().id.clone());
    }
    failure
}

fn fault(binding: &Binding, error: &heading::Error) -> Failure {
    match error {
        heading::Error::Excluded => refused(binding, Refusal::Excluded),
        heading::Error::Cancel => Code::Cancel.into(),
        heading::Error::Limit(..) | heading::Error::Storage(_) => Code::Limit.into(),
        heading::Error::Edit(..) => Code::Selection.into(),
    }
}

fn revision(binding: &Binding, bytes: &[u8]) -> Result<String> {
    let mut digest = Sha256::new();
    digest.update(&binding.plan(Direction::Read)?.pin().digest);
    digest.update(bytes);
    Ok(super::hex::encode(&digest.finalize()))
}

fn ordinal(value: Value) -> Option<usize> {
    let text = string(value)?;
    let n = text.parse::<usize>().ok()?;
    (n.to_string() == text).then_some(n)
}

fn kind(value: Value) -> Option<Kind> {
    Kind::named(&string(value)?)
}

fn lines(value: Value) -> Option<Vec<(Kind, String)>> {
    items(value, |v| {
        let mut fields = Fields::of(v)?;
        let kind = fields.required("kind", kind)?;
        let text = fields.required("text", string)?;
        fields.close()?;
        Some((kind, text))
    })
}

fn draft(values: &[(Kind, String)]) -> Vec<NewLine<'_>> {
    values
        .iter()
        .map(|(kind, text)| NewLine { kind: *kind, text })
        .collect()
}

enum Change {
    Set(usize, Kind, String),
    Remove(usize, Kind),
    Insert(usize, Option<usize>, Vec<(Kind, String)>),
}

fn change(value: Value) -> Option<Change> {
    let mut fields = Fields::of(value)?;
    let mut at = fields.required("at", Fields::of)?;
    let index = at.required("occurrence", ordinal)?;
    let change = match fields.required("change", string)?.as_str() {
        "remove" => Change::Remove(index, at.required("kind", kind)?),
        "set" => {
            let mut value = fields.required("value", Fields::of)?;
            let text = value.required("text", string)?;
            value.close()?;
            Change::Set(index, at.required("kind", kind)?, text)
        }
        "insert" => {
            let mut value = fields.required("value", Fields::of)?;
            let lines = value.required("lines", lines)?;
            value.close()?;
            Change::Insert(index, at.optional("under", ordinal)?, lines)
        }
        _ => return None,
    };
    at.close()?;
    fields.close()?;
    Some(change)
}

fn source(bytes: &str, binding: &Binding) -> Result<Vec<u8>> {
    if bytes.len() / 2 > binding.limits()[Quantity::Input] {
        return Err(Code::Limit.into());
    }
    decode(bytes)
}

impl Context<'_> {
    pub(super) fn edit_outline(
        &self,
        mut fields: Fields,
        bytes: &str,
        binding: &Binding,
    ) -> Result<Vec<u8>> {
        binding.plan(Direction::Edit)?;
        let base = fields.required("base", string).ok_or(Code::Selection)?;
        let changes = fields
            .required("changes", |v| items(v, change))
            .ok_or(Code::Route)?;
        fields.close().ok_or(Code::Route)?;
        if changes.len() > binding.limits()[Quantity::Values] {
            return Err(Code::Limit.into());
        }
        let input = source(bytes, binding)?;
        if base != revision(binding, &input)? {
            return Err(Code::Selection.into());
        }
        let text = std::str::from_utf8(&input).map_err(|_cause| Code::Type)?;
        let pass = binding.headings(&TAGS, self.stop)?;
        let fail = |e| fault(binding, &e);
        let doc = pass
            .run(|profile| heading::analyze(text, profile))
            .map_err(fail)?;
        let inserts: Vec<_> = changes
            .iter()
            .map(|c| match c {
                Change::Insert(_, _, v) => draft(v),
                _ => Vec::new(),
            })
            .collect();
        let edits: Vec<_> = changes
            .iter()
            .zip(&inserts)
            .map(|(c, lines)| match c {
                Change::Set(index, kind, value) => Edit::Replace {
                    index: *index,
                    kind: *kind,
                    value,
                },
                Change::Remove(index, kind) => Edit::Remove {
                    index: *index,
                    kind: *kind,
                },
                Change::Insert(before, under, _) => Edit::Insert {
                    before: *before,
                    under: *under,
                    lines,
                },
            })
            .collect();
        let product = pass
            .run(|profile| doc.edit(&edits, profile))
            .map_err(fail)?;
        self.reply(&[
            ("primary", Field::Hex(product.as_bytes())),
            ("status", Field::Text("edited")),
        ])
    }

    pub(super) fn outline(&self, doc: Value, local: &crate::host::Local) -> Result<Vec<u8>> {
        let mut fields = Fields::of(doc).ok_or(Code::Route)?;
        let op = fields.required("op", string).ok_or(Code::Route)?;
        let carrier = fields.required("carrier", string).ok_or(Code::Bind)?;
        let binding = local.outline(&carrier)?.ok_or(Refusal::Capability)?;
        let fail = |e| fault(&binding, &e);
        if op == "mask" {
            let text = fields.required("text", string).ok_or(Code::Route)?;
            fields.close().ok_or(Code::Route)?;
            let result = binding
                .mask(&text, self.stop)
                .map_err(|e| refused(&binding, e))?;
            return self.reply(&[
                ("status", Field::Text("masked")),
                ("text", Field::Text(&result)),
            ]);
        }
        if op == "author" {
            let values = fields.required("lines", lines).ok_or(Code::Route)?;
            fields.close().ok_or(Code::Route)?;
            if values.len() > binding.limits()[Quantity::Values] {
                return Err(Code::Limit.into());
            }
            binding.plan(Direction::Write)?;
            binding
                .plan(Direction::Read)?
                .feature(isotrip_format::Feature::Draft)
                .map_err(|e| refused(&binding, e))?;
            let result = binding
                .headings(&TAGS, self.stop)?
                .run(|profile| heading::author(&draft(&values), profile))
                .map_err(|e| match e {
                    heading::Error::Edit(..) => Code::Type.into(),
                    other => fail(other),
                })?;
            return self.reply(&[
                ("primary", Field::Hex(result.as_bytes())),
                ("status", Field::Text("authored")),
            ]);
        }
        self.read_outline(fields, &binding)
    }

    fn read_outline(&self, mut fields: Fields, binding: &Binding) -> Result<Vec<u8>> {
        let fail = |e| fault(binding, &e);
        let bytes = fields.required("source", string).ok_or(Code::Evidence)?;
        fields.close().ok_or(Code::Route)?;
        let input = source(&bytes, binding)?;
        let controls = binding.controls()?;
        let max = binding.limits()[Quantity::Product].min(super::COMMAND_BYTES);
        match &controls.rules {
            OutlineRules::Headings(_) => {
                let text = std::str::from_utf8(&input).map_err(|_cause| Code::Type)?;
                let doc = binding
                    .headings(&TAGS, self.stop)?
                    .run(|profile| heading::analyze(text, profile))
                    .map_err(fail)?;
                self.reply_within(
                    max,
                    &[
                        ("base", Field::Text(&revision(binding, &input)?)),
                        (
                            "nodes",
                            Field::With(&|out| {
                                out.list(doc.view().1, |out, node| {
                                    out.object(&[
                                        ("end", Field::Text(&node.span.end.to_string())),
                                        ("kind", Field::Text(node.kind.name())),
                                        (
                                            "parent",
                                            Field::from(
                                                node.parent.map(|i| i.to_string()).as_deref(),
                                            ),
                                        ),
                                        ("start", Field::Text(&node.span.start.to_string())),
                                    ])
                                })
                            }),
                        ),
                        ("status", Field::Text("outlined")),
                    ],
                )
            }
            OutlineRules::Blocks(_) => {
                let text = std::str::from_utf8(&input).map_err(|_cause| Code::Type)?;
                let scan = binding
                    .authoring(text, self.stop)
                    .map_err(|e| refused(binding, e))?;
                self.reply_within(
                    max,
                    &[
                        (
                            "headings",
                            Field::With(&|out| {
                                out.list(scan.headings(), |out, h| {
                                    out.object(&[
                                        ("end", Field::Text(&h.source.end.to_string())),
                                        ("level", Field::Text(&h.level.to_string())),
                                        ("start", Field::Text(&h.source.start.to_string())),
                                        ("text", Field::Text(&h.text)),
                                    ])
                                })
                            }),
                        ),
                        ("status", Field::Text("outlined")),
                    ],
                )
            }
        }
    }
}
