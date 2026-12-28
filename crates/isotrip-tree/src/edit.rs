// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Apply changes addressed against the original occurrence index.
use super::operation::splice::{Content, NumberError, Patch, SpliceError, decimal, splice};
use super::{Binding, Code, Error, Form, Kind, Tree, refusal};
use isotrip_core::Cancellation;
use isotrip_format::{Amounts, Direction, Feature, Plan, Quantity};

pub(crate) fn form(value: &Form) -> Result<(&str, &Form), Error> {
    let [(name, content)] = value.as_object().ok_or(Error::Route)?.members() else {
        return Err(Error::Route);
    };
    Ok((name, content))
}

pub(crate) fn content<'a>(value: &'a Form, plan: &Plan) -> Result<Content<'a>, Error> {
    let (name, value) = form(value)?;
    match name {
        "text" => Ok(Content::Text(value.as_str().ok_or(Code::Type)?)),
        "boolean" => Ok(Content::Boolean(value.as_bool().ok_or(Code::Type)?)),
        "null" if matches!(value, Form::Null) => Err(refusal(plan, Feature::NullContent)),
        "null" => Err(Code::Type.into()),
        "integer" | "float" => decimal(value.as_str().ok_or(Code::Type)?, name == "integer")
            .map_err(|error| match error {
                NumberError::Malformed => Code::Type.into(),
                NumberError::NonFinite => refusal(plan, Feature::NonFiniteNumber),
            }),
        _ => Err(Code::Capability.into()),
    }
}

struct Selection<'a> {
    tree: &'a Tree<'a>,
    stop: &'a Cancellation,
    left: &'a mut Amounts,
}

impl Selection<'_> {
    fn spend(&mut self, quantity: Quantity, count: usize) -> Result<(), Error> {
        self.stop.check().map_err(|_stop| Code::Cancel)?;
        self.left
            .spend(quantity, count)
            .map_err(|_limit| Code::Limit.into())
    }

    fn child(
        &mut self,
        parent: usize,
        key: Option<&str>,
        index: Option<usize>,
    ) -> Result<Option<usize>, Error> {
        let values = self.tree.values();
        let container = &values[parent];
        if !matches!(
            (container.kind(), key),
            (Kind::Object, Some(_)) | (Kind::Array, None)
        ) {
            return Err(Error::Selection);
        }
        let mut found = None;
        for (i, item) in values.iter().enumerate().skip(parent + 1) {
            if item.span().start >= container.span().end {
                break;
            }
            self.spend(Quantity::Work, 1)?;
            if item.parent() != Some(parent) {
                continue;
            }
            let matches = match key {
                Some(name) => {
                    item.member_name(self.tree.text())
                        .map_err(Error::Scan)?
                        .as_deref()
                        == Some(name)
                }
                None => Some(item.ordinal()) == index,
            };
            if matches {
                if key.is_none() {
                    return Ok(Some(i));
                }
                if found.replace(i).is_some() {
                    return Err(Error::Selection);
                }
            }
        }
        Ok(found)
    }

    fn target(&mut self, at: &Form) -> Result<usize, Error> {
        let ("path", steps) = form(at)? else {
            return Err(Code::Capability.into());
        };
        self.spend(Quantity::Work, 1)?;
        let mut parent = 0;
        for step in steps.as_array().ok_or(Error::Route)? {
            let (kind, value) = form(step)?;
            if !matches!(kind, "key" | "index") {
                return Err(Code::Capability.into());
            }
            let token = value.as_str().ok_or(Error::Selection)?;
            self.spend(Quantity::Scratch, token.len())?;
            let found = if kind == "key" {
                self.child(parent, Some(token), None)?
            } else {
                let ordinal = token.parse::<usize>().map_err(|_index| Error::Selection)?;
                if ordinal.to_string() != token {
                    return Err(Error::Selection);
                }
                self.child(parent, None, Some(ordinal))?
            };
            parent = found.ok_or(Error::Selection)?;
        }
        Ok(parent)
    }

    fn resolve<'a>(&mut self, change: &'a Form, plan: &Plan) -> Result<Patch<'a>, Error> {
        let fields = change.as_object().ok_or(Error::Route)?;
        let action = change["change"].as_str().ok_or(Error::Route)?;
        let count = match action {
            "set" => 3,
            "insert" => 4,
            "remove" => 2,
            _ => return Err(Error::Route),
        };
        if fields.members().len() != count {
            return Err(Error::Route);
        }
        let at = change.get("at").ok_or(Error::Route)?;
        if action == "remove" {
            return Err(refusal(plan, Feature::Removal));
        }
        let value = change.get("value").ok_or(Error::Route)?;
        let index = self.target(at)?;
        let target = &self.tree.values()[index];
        if action == "set" {
            if !target.kind().is_scalar() {
                return Err(refusal(plan, Feature::CompositeTarget));
            }
            return Ok(Patch::replace(target, content(value, plan)?));
        }
        let name = change["name"].as_str().ok_or(Error::Route)?;
        if plan.feature(Feature::Insertion).is_err() {
            return Err(refusal(plan, Feature::Insertion));
        }
        self.spend(Quantity::Scratch, name.len())?;
        if self.child(index, Some(name), None)?.is_some() {
            return Err(Error::Selection);
        }
        Ok(Patch::insert(target, name, content(value, plan)?))
    }
}

impl Binding {
    /// Apply disjoint scalar replacements and insertions against the original
    /// source. Preserve every other byte and reopen the entire product.
    /// # Errors
    /// Refuse invalid requests, unavailable or excluded forms, ambiguous
    /// selections, malformed bytes, cancellation and exhausted ceilings.
    pub fn edit(
        &self,
        source: &[u8],
        changes: &[Form],
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        let plan = self.plan(Direction::Edit)?;
        let mut left = self.receiver.limits;
        let tree = self.scan(source, &mut left, stop)?;
        let mut patches = Vec::new();
        let mut selection = Selection {
            tree: &tree,
            stop,
            left: &mut left,
        };
        for change in changes {
            patches.try_reserve(1).map_err(|_limit| Code::Limit)?;
            patches.push(selection.resolve(change, plan)?);
        }
        let product = splice(tree.text(), &mut patches, left[Quantity::Product]).map_err(
            |error| match error {
                SpliceError::Conflict => Error::Selection,
                SpliceError::Limit => Code::Limit.into(),
            },
        )?;
        drop(tree);
        if !changes.is_empty() {
            self.scan(&product, &mut left, stop)?;
        }
        Ok(product)
    }
}
