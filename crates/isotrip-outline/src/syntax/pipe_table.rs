// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Cells and alignment markers of pipe-delimited tables.

/// Split one row on unescaped pipes. Remove the optional opening and
/// closing delimiters and trim spaces and tabs at the edges of each cell.
/// Decode `\|` and `\\` and keep other escapes verbatim. Accept any line.
/// This operation has no error or panic conditions.
#[must_use]
pub fn cells(line: &str) -> Vec<String> {
    let body = line
        .trim_end_matches(['\r', '\n'])
        .trim_matches([' ', '\t']);
    // The row was recognized by its opening `|`, so that one is a
    // delimiter by construction and can be no escaped pipe.
    let body = body.strip_prefix('|').unwrap_or(body);
    let mut out: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut escaped = false;
    // Whether the last character read was a delimiter: how the row's
    // optional trailing `|` is told from an empty final cell.
    let mut closed = false;
    for c in body.chars() {
        closed = false;
        match (escaped, c) {
            (true, '|' | '\\') => cell.push(c),
            (true, other) => {
                cell.push('\\');
                cell.push(other);
            }
            (false, '\\') => {
                escaped = true;
                continue;
            }
            (false, '|') => {
                out.push(
                    std::mem::take(&mut cell)
                        .trim_matches([' ', '\t'])
                        .to_owned(),
                );
                closed = true;
            }
            (false, other) => cell.push(other),
        }
        escaped = false;
    }
    if escaped {
        cell.push('\\');
    }
    if !closed {
        out.push(cell.trim_matches([' ', '\t']).to_owned());
    }
    out
}

/// Return whether all cells mark a header separator with optional alignment.
/// Accept any slice. An empty row returns false. This operation has no
/// error or panic conditions.
#[must_use]
pub fn is_delimiter_row(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let body = cell.trim_start_matches(':').trim_end_matches(':');
            !body.is_empty() && body.bytes().all(|b| b == b'-')
        })
}
