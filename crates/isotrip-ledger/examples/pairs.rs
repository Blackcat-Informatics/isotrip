// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Pack the published loss matrix into the installed pairs of the registry.
//!
//! The matrix is the reviewed source. Its rows of a unit follow the installed
//! loss definition, so the pairs leave them out.
use isotrip_format::{Cancellation, canonical};
use isotrip_ledger::{LossMatrix, PairRule, PairSpec};
use std::collections::{BTreeMap, BTreeSet};
use std::{env, fs, io::Write};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn publication() -> Result<Vec<u8>> {
    let binding = isotrip_tree::events::installed(LossMatrix::DEFINITION)?;
    let source = include_bytes!("../tests/loss-matrix.json");
    let matrix: LossMatrix<'_> = binding.decode(source, &Cancellation::default())?;
    let mut meanings: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for loss in matrix.losses.into_iter().filter(|loss| loss.from != "unit") {
        let pairs = meanings.entry((loss.code, loss.note)).or_default();
        pairs.insert((loss.from, loss.to));
    }
    let mut rules = Vec::new();
    for ((code, note), pairs) in meanings {
        let (from, to): (BTreeSet<_>, BTreeSet<_>) = pairs.iter().cloned().unzip();
        let whole = from
            .iter()
            .flat_map(|from| to.iter().map(move |to| (from, to)))
            .filter(|(from, to)| from != to)
            .count();
        let rule = |from, to| PairRule {
            code: code.clone(),
            note: note.clone(),
            from,
            to,
        };
        // A loss that some pair of its sources and targets lacks has one rule
        // for each pair.
        if whole == pairs.len() {
            rules.push(rule(from, to));
        } else {
            rules.extend(
                pairs
                    .into_iter()
                    .map(|(from, to)| rule([from].into(), [to].into())),
            );
        }
    }
    Ok(canonical(&PairSpec { language: 1, rules })?)
}

fn main() -> Result<()> {
    let path = env::args_os().nth(1).ok_or("expected a new output file")?;
    fs::File::create_new(path)?.write_all(&publication()?)?;
    Ok(())
}

#[test]
fn installed_pairs_match_the_published_matrix() -> Result<()> {
    assert_eq!(publication()?, include_bytes!("../pairs.bin").as_slice());
    Ok(())
}
