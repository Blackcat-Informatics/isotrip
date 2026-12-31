// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! One small edition spans the shared publication and evidence boundary.
use super::{Result, Row, digest, fs, publish};
use isotrip_format::unpack;

#[test]
fn publication_recovers_sources_and_rejects_unbound_material() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("isotrip-spec-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let input = dir.join("src");
    fs::create_dir(&input)?;
    let source = "# Example\n\n**A-1.** Read the length.\n";
    fs::write(input.join("part.txt"), source)?;
    let recipe = dir.join("edition");
    let base = "edition\thttps://example.org/test\t1\tTest\tSample\tcommit\tpart.txt\nauthoring\t.txt\tapplication/n-quads\ndocument\t\tNormative\tA\nexpect\trequirement\t1\npage\tguide\tMap\tGuide\n";
    let annotation = format!(
        "node\tguide\tx\tconcept\tRead\tCount\tpart.txt\t0\t2\t{}\n",
        digest(source.as_bytes())
    );
    let link = "link\tguide#x\tdefines\tpart.txt#A-1\n";
    let valid = format!("{base}{annotation}{link}");
    fs::write(&recipe, &valid)?;
    let limit = 1 << 20;
    let out = dir.join("one");
    let pin = publish(&recipe, &input, &out, limit, None)?;
    assert_eq!(
        pin,
        publish(&recipe, &input, &dir.join("two"), limit, None)?
    );
    let root = fs::read(out.join("directory"))?;
    assert_eq!(digest(&root), super::encode(&pin.digest));
    let pages: Vec<Row> = unpack(&root, limit)?;
    let objects = out.join("objects");
    let part = &pages[1];
    let rows: Vec<Row> = unpack(&fs::read(objects.join(&part[4]))?, limit)?;
    let rule = rows.last().ok_or("missing rule")?;
    let span = rule[5].parse::<usize>()?..rule[6].parse::<usize>()?;
    assert_eq!(source.get(span), Some(rule[3].as_str()));
    assert!(rule[9].contains("~defines\tguide#x"));
    let graph = fs::read_to_string(objects.join(&part[7]))?;
    assert_eq!(digest(graph.as_bytes()), part[7]);
    assert!(graph.contains("https://isotrip.dev/specification/~defines"));
    assert_eq!(
        fs::read(objects.join(digest(source.as_bytes())))?,
        source.as_bytes()
    );
    for (name, bad, expected) in [
        (
            "dangling",
            valid.replace("#A-1", "#missing"),
            "unresolved defines",
        ),
        (
            "stale",
            valid.replace(&digest(source.as_bytes()), "stale"),
            "stale source",
        ),
        (
            "span",
            valid.replace("\t0\t2\t", "\t0\t999\t"),
            "outside source",
        ),
        (
            "coverage",
            valid.replace("requirement\t1", "requirement\t2"),
            "coverage requirement",
        ),
    ] {
        fs::write(&recipe, bad)?;
        let target = dir.join(name);
        let err = publish(&recipe, &input, &target, limit, None)
            .err()
            .ok_or("accepted invalid publication")?;
        assert!(err.to_string().contains(expected), "{err}");
        assert!(!target.join("directory").try_exists()?);
    }
    fs::remove_dir_all(dir)?;
    Ok(())
}
