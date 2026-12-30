// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The layout of written JSON: compact by default, and broken into lines down
//! to a declared level.
use isotrip_value::json::{Json, Layout};
use isotrip_value::{Model, ModelError, encode};

#[derive(Model)]
struct Site {
    line: u32,
    path: Option<String>,
}

#[derive(Model)]
struct Row {
    code: String,
    sites: Option<Vec<Site>>,
}

#[derive(Model)]
struct Report {
    rows: Vec<Row>,
    rest: Vec<Row>,
}

fn written(layout: Layout) -> Result<String, ModelError> {
    let site = |line, path: Option<&str>| Site {
        line,
        path: path.map(str::to_owned),
    };
    let report = Report {
        rows: vec![
            Row {
                code: "a".to_owned(),
                sites: Some(vec![site(1, None), site(2, Some("x"))]),
            },
            Row {
                code: "b".to_owned(),
                sites: Some(Vec::new()),
            },
        ],
        rest: Vec::new(),
    };
    let mut out = Vec::new();
    encode(&Json::default().with_layout(layout), &report, &mut out)?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

#[test]
fn lines_break_down_to_the_declared_level_and_compact_is_the_default() -> Result<(), ModelError> {
    assert_eq!(
        written(Layout::Pretty {
            indent: 2,
            levels: 3
        })?,
        r#"{
  "rows": [
    {
      "code": "a",
      "sites": [{"line": 1, "path": null}, {"line": 2, "path": "x"}]
    },
    {
      "code": "b",
      "sites": []
    }
  ],
  "rest": [
  ]
}
"#
    );
    // The option around `sites` adds no level to its elements.
    assert!(
        written(Layout::Pretty {
            indent: 1,
            levels: 5
        })?
        .contains("\n   \"sites\": [\n    {\n     \"line\": 1,")
    );
    // Every level breaks, and an empty list stays on one line.
    let indented = written(Layout::Indented { indent: 2 })?;
    assert!(indented.starts_with("{\n  \"rows\": [\n    {\n      \"code\": \"a\",\n"));
    assert!(indented.contains("\n        {\n          \"line\": 1,\n"));
    assert!(indented.ends_with("\"sites\": []\n    }\n  ],\n  \"rest\": []\n}\n"));
    assert_eq!(
        written(Layout::default())?,
        r#"{"rows":[{"code":"a","sites":[{"line":1,"path":null},{"line":2,"path":"x"}]},{"code":"b","sites":[]}],"rest":[]}"#
    );
    Ok(())
}
