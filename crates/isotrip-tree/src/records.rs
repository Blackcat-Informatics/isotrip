// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Flat named records with an occurrence-level account of cells lost.
use super::{Binding, Code, Error, Kind};
use isotrip_core::Cancellation;
use isotrip_format::Quantity;
use isotrip_value::{Compound, Encode, Event, ModelError, ModelPath, OrderedMap, ValueWriter};
use std::borrow::Cow;

/// A reopened product and every cell missing from it.
#[derive(Debug)]
pub struct Written {
    /// Encoded records.
    pub bytes: Vec<u8>,
    /// Record number starting at one and zero-based column, absent for a whole record.
    pub lost: Vec<(usize, Option<usize>)>,
}

/// One record as a map from field name to the cell in the same column.
/// `order` lists the columns in ascending name order, one for each distinct name,
/// and every listed column exists in `fields` and `row`.
struct Record<'a, F, V> {
    order: &'a [usize],
    fields: &'a [F],
    row: &'a [V],
}

impl<F: AsRef<str>, V: AsRef<str>> Encode for Record<'_, F, V> {
    fn encode(
        &self,
        path: &ModelPath<'_>,
        writer: &mut dyn ValueWriter,
    ) -> std::result::Result<(), ModelError> {
        writer.write(
            path,
            Event::Begin {
                kind: Compound::Map,
                members: Some(self.order.len()),
            },
        )?;
        for (index, &column) in self.order.iter().enumerate() {
            let at = path.index(index);
            self.fields[column].as_ref().encode(&at, writer)?;
            self.row[column].as_ref().encode(&at, writer)?;
        }
        writer.write(path, Event::End)
    }
}

/// The columns in ascending name order. The last column of a repeated name
/// stands for that name.
fn name_order(fields: &[impl AsRef<str>]) -> Vec<usize> {
    let name = |column: usize| fields[column].as_ref();
    let mut order: Vec<usize> = (0..fields.len()).collect();
    order.sort_unstable_by(|&a, &b| name(a).cmp(name(b)).then(b.cmp(&a)));
    order.dedup_by(|later, kept| name(*later) == name(*kept));
    order
}

impl Binding {
    /// Write named records, then identify each original cell absent from the product.
    /// # Errors
    /// Reject a missing header, uneven width, exceeded ceiling or failed reopening.
    pub fn write_records(
        &self,
        rows: &[Vec<impl AsRef<str>>],
        limit: usize,
        stop: &Cancellation,
    ) -> Result<Written, Error> {
        let limit = limit.min(self.receiver.limits[Quantity::Product]);
        let (fields, body) = rows.split_first().ok_or(Code::Type)?;
        if body.iter().any(|row| row.len() != fields.len()) {
            return Err(Code::Type.into());
        }
        // Every input cell is compared, including the ones omitted by name.
        // Only bytes reaching the encoder count toward the product.
        stop.check().map_err(|_stop| Code::Cancel)?;
        if fields.len().saturating_mul(body.len()) > self.receiver.limits[Quantity::Work] {
            return Err(Code::Limit.into());
        }
        let order = if body.is_empty() {
            Vec::new()
        } else {
            name_order(fields)
        };
        let records: Vec<_> = body
            .iter()
            .map(|row| Record {
                order: &order,
                fields,
                row,
            })
            .collect();
        let bytes = self.encode(&records, limit, stop)?;
        drop(records);
        let lost = self.check_records(&bytes, fields, body, &order)?;
        Ok(Written { bytes, lost })
    }

    /// Reopen the encoded records and read each field against its source cell.
    /// Return the cells that the records do not carry; data records count from
    /// one. A column is carried only when a member of its own exists: of columns
    /// that share a name the encoder writes the last one, so each earlier one is
    /// lost whatever its value. A member that no column accounts for is an excess
    /// of its record.
    fn check_records(
        &self,
        bytes: &[u8],
        fields: &[impl AsRef<str>],
        body: &[Vec<impl AsRef<str>>],
        owners: &[usize],
    ) -> Result<Vec<(usize, Option<usize>)>, Error> {
        let checked: Vec<OrderedMap<Cow<'_, str>, Cow<'_, str>>> = self.decode_admitted(bytes)?;
        let mut owned = vec![false; fields.len()];
        for &column in owners {
            owned[column] = true;
        }
        let mut lost = Vec::new();
        for (index, row) in body.iter().enumerate() {
            let Some(record) = checked.get(index) else {
                lost.push((index + 1, None));
                continue;
            };
            for (column, (field, cell)) in fields.iter().zip(row).enumerate() {
                let carried = owned[column]
                    && record.get(field.as_ref()).map(AsRef::as_ref) == Some(cell.as_ref());
                if !carried {
                    lost.push((index + 1, Some(column)));
                }
            }
            if record.iter().len() > owners.len() {
                lost.push((index + 1, None));
            }
        }
        lost.extend((body.len()..checked.len()).map(|index| (index + 1, None)));
        Ok(lost)
    }

    /// Read an object or homogeneous array of flat records as a table.
    /// Other shapes have no record interpretation.
    /// # Errors
    /// Reject a failed traversal or an unrepresentable text value.
    pub fn records(
        &self,
        bytes: &[u8],
        stop: &Cancellation,
    ) -> Result<Option<Vec<Vec<String>>>, Error> {
        let doc = self.read(bytes, stop)?;
        let mut names = Vec::new();
        let mut rows = Vec::new();
        let mut record = None;
        // Equal paths under the first object identify duplicate members.
        let mut first = std::collections::BTreeSet::new();
        for (index, value) in doc.values().iter().enumerate() {
            match value.kind() {
                Kind::Array if index == 0 => continue,
                Kind::Object
                    if index == 0
                        || value.parent() == Some(0) && doc.values()[0].kind() == Kind::Array =>
                {
                    if record.is_some() && rows.last().map(Vec::len) != Some(names.len()) {
                        return Ok(None);
                    }
                    record = Some(index);
                    rows.push(Vec::new());
                    continue;
                }
                kind if kind.is_scalar() && record.is_some() && value.parent() == record => {}
                _ => return Ok(None),
            }
            stop.check().map_err(|_stop| Code::Cancel)?;
            let item = doc.item(index)?;
            let key = item.key.ok_or(Code::Type)?;
            if key.is_empty() {
                return Ok(None);
            }
            if rows.len() == 1 {
                if !first.insert(value.path()) {
                    return Ok(None);
                }
                names.push(key.into_owned());
            } else if names.get(value.ordinal()).map(String::as_str) != Some(key.as_ref()) {
                return Ok(None);
            }
            let text = item
                .content
                .map_or_else(|| value.kind().name().to_owned(), Cow::into_owned);
            rows.last_mut().ok_or(Code::Type)?.push(text);
        }
        if names.is_empty() || rows.last().map(Vec::len) != Some(names.len()) {
            return Ok(None);
        }
        rows.insert(0, names);
        Ok(Some(rows))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits_cover_repeated_keys_and_escapes() -> Result<(), Error> {
        let binding = crate::installed();
        let stop = Cancellation::default();
        let write = |rows: &[Vec<&str>], limit| binding.write_records(rows, limit, &stop);
        let rows = [vec!["name"], vec!["a"], vec!["\""]];
        let expected = br#"[{"name":"a"},{"name":"\""}]"#;
        assert_eq!(write(&rows, expected.len())?.bytes, expected);
        assert!(write(&rows, expected.len() - 1).is_err());
        assert_eq!(
            write(&rows, 7).expect_err("repeated name").code(),
            Code::Limit
        );
        // A repeated field name writes its last column, and the reopened
        // record lacks the first. An output refusal takes precedence.
        let repeated = [vec!["abcdefghijk", "abcdefghijk"], vec!["1", "2"]];
        let retained = br#"[{"abcdefghijk":"2"}]"#;
        let result = write(&repeated, retained.len())?;
        assert_eq!(result.bytes, retained);
        assert_eq!(result.lost, [(1, Some(0))]);
        assert!(write(&repeated, retained.len() - 1).is_err());
        // The loss does not depend on the values: equal cells lose a column
        // too, and each record of the table is charged.
        let equal = [vec!["a", "a"], vec!["1", "1"], vec!["1", "2"]];
        assert_eq!(write(&equal, 64)?.lost, [(1, Some(0)), (2, Some(0))]);
        let distinct = [vec!["a", "b"], vec!["1", "1"]];
        assert_eq!(write(&distinct, 64)?.lost, []);
        // A member that no column accounts for is an excess of its record.
        let fields = ["a"];
        let body = [vec!["1"]];
        let extra = br#"[{"a":"1","z":"2"}]"#;
        assert_eq!(
            binding.check_records(extra, &fields, &body, &[0])?,
            [(1, None)]
        );
        Ok(())
    }
}
