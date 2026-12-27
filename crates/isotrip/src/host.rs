// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! File and foreign host conversion through the shared intermediate.
use crate::convert::{Cancellation, Engine, Physical, Typed};
use isotrip_format::{Alias, Amounts, Code, Directions, Interpretation, Registry};
use isotrip_profile::Source;
use std::sync::Arc;

pub(crate) struct Local {
    pub registry: Registry,
    pub limits: Amounts,
    pub storage: Vec<(Alias, Directions)>,
}

impl Local {
    pub(crate) fn installed(limits: Amounts) -> Self {
        Self {
            registry: isotrip_columnar::registry(),
            limits,
            storage: Vec::new(),
        }
    }

    pub(crate) fn receiver(&self) -> isotrip_exchange::Receiver<'_> {
        isotrip_exchange::Receiver {
            tables: &isotrip_columnar::Operations,
            registry: &self.registry,
            limits: self.limits,
            storage: &self.storage,
        }
    }

    pub(crate) fn physical(&self) -> Result<Physical, Code> {
        let mut host = Physical::new(self.limits);
        for (alias, spec) in self.registry.carriers() {
            let selected = self
                .storage
                .iter()
                .find(|(key, _)| key == alias)
                .map_or_else(
                    || Arc::clone(spec),
                    |(_, plans)| plans.reader().definition(),
                );
            match Directions::compile(&self.registry, Arc::clone(&selected)) {
                Ok(pair) => {
                    host =
                        install_reader(host, alias, Arc::new(pair.reader().clone()), self.limits);
                    host = install_writer(host, alias, Arc::new(pair), self.limits);
                }
                Err(Code::Capability) => {
                    match self
                        .registry
                        .compile(selected, isotrip_format::Direction::Read)
                    {
                        Ok(reader) => {
                            host = install_reader(host, alias, Arc::new(reader), self.limits);
                        }
                        Err(Code::Capability) => host = host.register(alias.clone()),
                        Err(code) => return Err(code),
                    }
                }
                Err(code) => return Err(code),
            }
        }
        Ok(host)
    }
}

fn install_reader(
    host: Physical,
    alias: &Alias,
    reader: Arc<isotrip_format::Plan>,
    limits: Amounts,
) -> Physical {
    let read = Arc::clone(&reader);
    let structural = reader.binding().dialect.is_none() || !reader.columns().is_empty();
    let host = host.reading(alias.clone(), move |profile, bytes, stop| {
        let source = Source::from_bytes(profile.codec(), bytes);
        let projection = isotrip_columnar::read_with(&read, profile, source, limits, false, stop)?;
        let fields = profile.binding().columns.to_vec();
        let (rows, dataset) = projection.into_rows_and_dataset();
        Ok(Typed {
            fields,
            rows,
            dataset: Some(dataset),
        })
    });
    if !structural {
        return host;
    }
    host.inferring(alias.clone(), move |_, bytes, limits, stop| {
        let (fields, rows) = isotrip_columnar::describe(&reader, bytes, limits, stop)?;
        Ok(Typed {
            fields,
            rows,
            dataset: None,
        })
    })
}

fn install_writer(
    host: Physical,
    alias: &Alias,
    pair: Arc<Directions>,
    limits: Amounts,
) -> Physical {
    let plans = Arc::clone(&pair);
    host.writing(alias.clone(), move |profile, rows, stop| {
        Ok(isotrip_columnar::write_with(
            plans.writer(),
            plans.reader(),
            profile,
            rows,
            limits,
            false,
            stop,
        )?)
    })
    .structural(alias.clone(), move |_, fields, rows, limits, stop| {
        Ok(isotrip_columnar::write_table(
            pair.writer(),
            pair.reader(),
            fields,
            rows,
            limits,
            stop,
        )?)
    })
}

/// Link a receiver's physical operations to its registered definitions and ceilings.
/// Withdrawn directions remain unavailable.
/// # Errors
/// Reject a registration that shadows a document format or an invalid declaration.
pub fn physical(registry: Registry, limits: Amounts) -> Result<Physical, Code> {
    validate(&registry)?;
    Local {
        registry,
        limits,
        storage: Vec::new(),
    }
    .physical()
}

pub(crate) fn validate(registry: &Registry) -> Result<(), Code> {
    for (alias, spec) in registry.carriers() {
        if std::iter::once(&alias.name)
            .chain(&alias.alternate)
            .any(|name| crate::convert::Endpoint::reserved(name))
        {
            return Err(Code::Conflict);
        }
        match Directions::compile(registry, spec.clone()) {
            Ok(_) | Err(Code::Capability) => (),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[expect(
    clippy::expect_used,
    reason = "The embedded catalog is immutable and checked by the publication test."
)]
fn installed(limits: Amounts) -> Physical {
    Local::installed(limits)
        .physical()
        .expect("invalid embedded storage definitions")
}

/// Build the installed engine under the receiver's physical ceilings.
/// A binding can further restrict the allowed work.
/// # Panics
/// Panics if the embedded distribution is corrupt.
#[must_use]
pub fn engine(stop: &Cancellation, limits: Amounts) -> Engine<'_> {
    Engine::new(stop).with_physical(installed(limits))
}

/// Build the installed engine with a shared cancellation token for prepared
/// queries. Apply the receiver's physical ceilings and any tighter binding limits.
/// # Panics
/// Panics if the embedded distribution is corrupt.
#[must_use]
pub fn shared_engine(stop: &Arc<Cancellation>, limits: Amounts) -> Engine<'_> {
    Engine::shared(stop).with_physical(installed(limits))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::{Error, Format, Unit};
    use crate::convert::{Preset, loss::conversion as report, portable_limits};
    use std::sync::Arc;
    /// The independent `PyArrow` file uses uncompressed PLAIN V2 pages with no
    /// dictionary. Rows distinguish a null from empty text and retain list nulls.
    #[test]
    fn parquet_rechecks_the_cached_projection_before_export() -> Result<(), Error> {
        let stop = Cancellation::default();
        let engine = engine(&stop, Amounts::PORTABLE);
        let data = include_bytes!("../tests/list-v2.parquet");
        let origin = engine.endpoint("parquet")?;
        let unit = engine.read(origin.format.clone(), data)?;
        let target = Format::Csv.into();
        let product = engine.export(&unit, &target, Preset::Sidecar)?;
        assert_eq!(
            product.primary,
            b"region,comment\r\nAB,\"a, b\"\r\n\"\",\"\"\r\n\"\",\"y, \"\r\n"
        );
        for (loss, count) in [(report::NULL, 1), (report::LIST, 3)] {
            assert_eq!(
                product.ledger.steps()[0]
                    .realized
                    .as_deref()
                    .ok_or("not observed")?
                    .entries()
                    .iter()
                    .filter(|entry| entry.code == loss.0)
                    .count(),
                count
            );
        }
        let restored = engine.recover(&product, &target)?;
        assert_eq!(
            engine.export(&restored, &origin, Preset::Strict)?.primary,
            data
        );
        let mut assets = unit.assets().to_vec();
        assets[1].source = b"region,comment\r\nAB,forged\r\n".to_vec();
        let forged = Unit::attach(
            Arc::clone(unit.explicit()),
            assets,
            portable_limits().2.unit,
            &stop,
        )?;
        let error = engine
            .export(&forged, &target, Preset::Useful)
            .expect_err("forged cached cells");
        assert!(error.to_string().contains("does not match"));
        Ok(())
    }
}
