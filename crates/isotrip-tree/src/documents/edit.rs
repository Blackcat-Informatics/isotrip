// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Atomic edits resolved against the admitted source tree.
use super::{Binding, Source};
use crate::operation::{
    assignment::locate::Document,
    flow,
    locate::{Fault, Location, Step},
    splice::{Content, Patch, Spelling, SpliceError, assemble},
};
use crate::{
    Error, Form,
    edit::{content, form},
    refusal,
};
use isotrip_format::{Amounts, Cancellation, Code, Direction, Feature, Plan, Quantity};

fn path<'a>(at: &'a Form, left: &mut Amounts) -> Result<Vec<Step<'a>>, Error> {
    let ("path", steps) = form(at)? else {
        return Err(Code::Capability.into());
    };
    let steps = steps.as_array().ok_or(Error::Route)?;
    if steps.len() > left[Quantity::Depth] {
        return Err(Code::Limit.into());
    }
    let mut path = Vec::new();
    left.spend(
        Quantity::Scratch,
        std::mem::size_of::<Step<'_>>().saturating_mul(steps.len()),
    )
    .map_err(|_q| Code::Limit)?;
    path.try_reserve_exact(steps.len())
        .map_err(|_reserve| Code::Limit)?;
    for step in steps {
        let (kind, token) = form(step)?;
        let token = token.as_str().ok_or(Error::Selection)?;
        left.spend(Quantity::Scratch, token.len())
            .map_err(|_q| Code::Limit)?;
        path.push(match kind {
            "key" => Step::Key(token),
            "index" => {
                let n = token
                    .parse::<usize>()
                    .map_err(|_invalid| Error::Selection)?;
                if n.to_string() != token {
                    return Err(Error::Selection);
                }
                Step::Index(n)
            }
            _ => return Err(Code::Capability.into()),
        });
    }
    Ok(path)
}

impl Source<'_> {
    fn locate(
        &self,
        shared: &flow::locate::Shared,
        steps: &[Step<'_>],
        name: Option<&str>,
        left: &mut Amounts,
    ) -> Result<Location<'_>, Fault> {
        let scratch = left[Quantity::Scratch];
        let cost = match self {
            Self::Assignments(_, (nodes, statements, _)) => {
                nodes.len().saturating_add(statements.len())
            }
            Self::Stream(syntax) => syntax.nodes().count(),
        };
        left.spend(Quantity::Work, cost)
            .map_err(|_q| Fault::Limit)?;
        let location = match self {
            Self::Assignments(text, (nodes, statements, keys)) => Document {
                text,
                nodes,
                statements,
                keys,
            }
            .locate(steps, name, scratch)?,
            Self::Stream(syntax) => flow::locate::locate(shared, syntax, steps, name, scratch)?,
        };
        if let Location::Member { prefix, indent, .. } = &location {
            left.spend(Quantity::Scratch, prefix.len().saturating_add(indent.len()))
                .map_err(|_q| Fault::Limit)?;
        }
        Ok(location)
    }

    fn change<'a>(
        &'a self,
        shared: &flow::locate::Shared,
        change: &'a Form,
        plan: &Plan,
        left: &mut Amounts,
        patches: &mut Vec<Patch<'a>>,
    ) -> Result<(), Error> {
        let count = change.as_object().ok_or(Error::Route)?.members().len();
        let at = change.get("at").ok_or(Error::Route)?;
        let name = match (change["change"].as_str(), count) {
            (Some("set"), 3) => None,
            (Some("insert"), 4) => {
                let name = change["name"].as_str().ok_or(Error::Route)?;
                if plan.feature(Feature::Insertion).is_err() {
                    return Err(refusal(plan, Feature::Insertion));
                }
                left.spend(Quantity::Scratch, name.len())
                    .map_err(|_q| Code::Limit)?;
                Some(name)
            }
            (Some("remove"), 2) => return Err(refusal(plan, Feature::Removal)),
            _ => return Err(Error::Route),
        };
        let steps = path(at, left)?;
        let value = content(change.get("value").ok_or(Error::Route)?, plan)?;
        if let (Self::Assignments(..), Content::Decimal(text)) = (self, &value)
            && text.parse::<i64>().is_err()
            && plan.feature(Feature::WideInteger).is_err()
        {
            return Err(refusal(plan, Feature::WideInteger));
        }
        let location = self
            .locate(shared, &steps, name, left)
            .map_err(|fault| match fault {
                Fault::Selection => Error::Selection,
                Fault::Compound => refusal(plan, Feature::CompositeTarget),
                Fault::Limit => Code::Limit.into(),
            })?;
        Patch::document(patches, location, name, value).map_err(|_conflict| Error::Selection)
    }
}

impl Binding {
    /// Apply disjoint changes against original occurrences and reopen the complete result.
    /// # Errors
    /// Reject invalid requests, ambiguous addresses, unsupported features, limits and cancellation.
    pub fn edit(
        &self,
        bytes: &[u8],
        changes: &[Form],
        stop: &Cancellation,
    ) -> Result<Vec<u8>, Error> {
        let plan = self.plan(Direction::Edit)?;
        let mut left = self.receiver.limits;
        let source = self.scan(bytes, &mut left, stop, crate::assignment::Retain::Source)?;
        if changes.len() > left[Quantity::Values] {
            return Err(Code::Limit.into());
        }
        let count = changes.len().checked_mul(2).ok_or(Code::Limit)?;
        left.spend(
            Quantity::Scratch,
            count.saturating_mul(size_of::<Patch<'_>>()),
        )
        .map_err(|_q| Code::Limit)?;
        let mut patches = Vec::new();
        patches
            .try_reserve_exact(count)
            .map_err(|_reserve| Code::Limit)?;
        let shared = match &source {
            Source::Stream(syntax) if !changes.is_empty() => {
                left.spend(Quantity::Work, syntax.nodes().count())
                    .map_err(|_q| Code::Limit)?;
                let shared = flow::locate::Shared::collect(syntax, left[Quantity::Scratch])
                    .map_err(|_fault| Code::Limit)?;
                left.spend(Quantity::Scratch, shared.bytes())
                    .map_err(|_q| Code::Limit)?;
                shared
            }
            _ => flow::locate::Shared::default(),
        };
        for change in changes {
            stop.check().map_err(|_stop| Code::Cancel)?;
            source.change(&shared, change, plan, &mut left, &mut patches)?;
        }
        let (text, spelling) = match &source {
            Source::Assignments(text, ..) => (*text, Spelling::Table),
            Source::Stream(syntax) => (
                syntax.source(),
                Spelling::Flow {
                    scratch: left[Quantity::Scratch],
                },
            ),
        };
        let product = assemble(
            text,
            &mut patches,
            left[Quantity::Product].min(left[Quantity::Input]),
            spelling,
        )
        .map_err(|fault| match fault {
            SpliceError::Conflict => Error::Selection,
            SpliceError::Limit => Code::Limit.into(),
        })?;
        drop(patches);
        drop(shared);
        drop(source);
        if !changes.is_empty() {
            self.scan(&product, &mut left, stop, crate::assignment::Retain::Nodes)?;
        }
        Ok(product)
    }
}
