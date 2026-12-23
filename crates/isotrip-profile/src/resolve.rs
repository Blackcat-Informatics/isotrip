// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Iterative postorder. An imported declaration contributes once per closure.

use super::{
    Arc, BTreeMap, Code, Contribution, Dependency, Json, Meter, Origin, Phase, Pin, Quantity,
    Result, Store, grammar,
};
use std::cmp::Ordering;

struct Frame {
    pin: Arc<Pin>,
    declaration: grammar::Declaration,
    next: usize,
    height: usize,
    edges: Vec<usize>,
}

impl Frame {
    fn enter(pin: &Pin, store: &Store, m: &mut Meter<'_>) -> Result<Self> {
        m.locate(pin, "");
        m.add(Quantity::Pins, 1)?;
        m.reserve(1, size_of::<Frame>() + size_of::<Dependency>())?;
        let bytes = store
            .get(pin)
            .ok_or_else(|| m.error(Code::Bind, "unauthorized or unavailable declaration"))?;
        let declaration = grammar::parse(bytes, m)?;
        Ok(Self {
            pin: Arc::clone(&m.pin),
            declaration,
            next: 0,
            height: 0,
            edges: Vec::new(),
        })
    }
}

struct Resolved {
    pin: Arc<Pin>,
    index: usize,
    height: usize,
}

pub(super) struct Closure {
    pub(super) nodes: Vec<Dependency>,
    pub(super) entries: Vec<Contribution>,
}

pub(super) fn resolve(root: &Pin, store: &Store, m: &mut Meter<'_>) -> Result<Closure> {
    let mut stack = vec![Frame::enter(root, store, m)?];
    let mut seen = BTreeMap::from([(root.id.clone(), None::<Resolved>)]);
    let mut nodes = Vec::new();
    let mut entries = Vec::new();
    while let Some(mut frame) = stack.pop() {
        m.poll()?;
        if let Some(pin) = frame.declaration.imports.get(frame.next) {
            m.locate(pin, "");
            let depth = stack.len() + 1;
            m.peak(Quantity::Path, depth)?;
            match seen.get(&pin.id) {
                Some(Some(parent)) if *parent.pin == *pin => {
                    m.peak(Quantity::Path, depth + parent.height)?;
                    frame.height = frame.height.max(parent.height + 1);
                    frame.edges.push(parent.index);
                    frame.next += 1;
                    stack.push(frame);
                }
                Some(_) => return Err(m.error(Code::Bind, "cycle or conflicting identity")),
                None => {
                    let child = Frame::enter(pin, store, m)?;
                    seen.insert(pin.id.clone(), None);
                    stack.push(frame);
                    stack.push(child);
                }
            }
            continue;
        }
        let index = nodes.len();
        seen.insert(
            frame.pin.id.clone(),
            Some(Resolved {
                pin: Arc::clone(&frame.pin),
                index,
                height: frame.height,
            }),
        );
        nodes.push(Dependency {
            pin: (*frame.pin).clone(),
            imports: frame.edges,
        });
        m.reserve(
            frame.declaration.members.len(),
            size_of::<Contribution>() + size_of::<Origin>(),
        )?;
        for (member, value, pointer) in frame.declaration.members {
            entries.push(Contribution {
                member,
                value,
                origins: vec![Origin {
                    declaration: index,
                    pointer,
                }],
            });
        }
    }
    m.phase = Phase::Composition;
    m.locate(root, "");
    Ok(Closure { nodes, entries })
}

fn order(a: &Json, b: &Json) -> Ordering {
    match (a, b) {
        (Json::Null, Json::Null) => Ordering::Equal,
        (Json::Null, _) => Ordering::Less,
        (_, Json::Null) => Ordering::Greater,
        (Json::String(x), Json::String(y)) => x.cmp(y),
        (Json::Array(x), Json::Array(y)) => {
            for (left, right) in x.iter().zip(y) {
                let result = order(left, right);
                if result != Ordering::Equal {
                    return result;
                }
            }
            x.len().cmp(&y.len())
        }
        (Json::String(_), _) => Ordering::Less,
        _ => Ordering::Greater,
    }
}

impl Closure {
    pub(super) fn merge(&mut self, m: &mut Meter<'_>) -> Result<()> {
        let mut assigned = BTreeMap::new();
        for entry in &self.entries {
            m.poll()?;
            if grammar::MEMBERS[..5].contains(&entry.member)
                && let Some(old) = assigned.insert(entry.member, &entry.value)
                && *old != entry.value
            {
                self.locate(entry, m);
                return Err(m.error(Code::Conflict, "conflicting assignments"));
            }
        }
        for required in &grammar::MEMBERS[..4] {
            if !assigned.contains_key(required) {
                m.at.pointer = Some(format!("/{required}"));
                return Err(m.schema("missing mapping component"));
            }
        }
        let rank = |e: &Contribution| grammar::MEMBERS.iter().position(|k| *k == e.member);
        self.entries.sort_by(|a, b| {
            rank(a)
                .cmp(&rank(b))
                .then_with(|| order(&a.value, &b.value))
        });
        self.entries.dedup_by(|a, b| {
            if a.member != b.member || a.value != b.value {
                return false;
            }
            b.origins.append(&mut a.origins);
            true
        });
        Ok(())
    }

    pub(super) fn locate(&self, entry: &Contribution, m: &mut Meter<'_>) {
        let origin = &entry.origins[0];
        m.locate(&self.nodes[origin.declaration].pin, &origin.pointer);
    }

    pub(super) fn entries<'a>(
        &'a self,
        member: &'static str,
    ) -> impl Iterator<Item = &'a Contribution> {
        self.entries.iter().filter(move |e| e.member == member)
    }

    pub(super) fn one(&self, member: &'static str, m: &mut Meter<'_>) -> Result<&Json> {
        let entry = self
            .entries(member)
            .next()
            .ok_or_else(|| m.schema("missing assignment"))?;
        self.locate(entry, m);
        Ok(&entry.value)
    }
}
