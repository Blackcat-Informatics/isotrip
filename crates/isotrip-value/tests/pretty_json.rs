// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The layout that a JSON writer emits: compact by default, and pretty when
//! the codec declares it.
use isotrip_value::json::{Json, Layout};
use isotrip_value::{Model, encode};

#[derive(Model)]
struct Row {
    code: String,
    intentional: bool,
    note: Option<String>,
}

fn rows() -> Vec<Row> {
    vec![
        Row {
            code: "a".to_owned(),
            intentional: true,
            note: None,
        },
        Row {
            code: "b".to_owned(),
            intentional: false,
            note: Some("x".to_owned()),
        },
    ]
}

fn written(codec: &Json) -> String {
    let mut out = Vec::new();
    encode(codec, &rows(), &mut out).expect("the rows encode");
    String::from_utf8(out).expect("JSON is UTF-8")
}

#[test]
fn a_pretty_layout_breaks_each_element_and_member_and_compact_stays_the_default() {
    let pretty = Json::default().with_layout(Layout::Pretty { indent: 2 });
    assert_eq!(
        written(&pretty),
        concat!(
            "[\n",
            "  {\n",
            "    \"code\": \"a\",\n",
            "    \"intentional\": true,\n",
            "    \"note\": null\n",
            "  },\n",
            "  {\n",
            "    \"code\": \"b\",\n",
            "    \"intentional\": false,\n",
            "    \"note\": \"x\"\n",
            "  }\n",
            "]\n",
        )
    );
    assert_eq!(
        written(&Json::default()),
        r#"[{"code":"a","intentional":true,"note":null},{"code":"b","intentional":false,"note":"x"}]"#
    );
}
