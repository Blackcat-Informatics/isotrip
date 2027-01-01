// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The exact schema text plus a structural path identifies each domain.

use super::{Engine, Error, Integer, Json, Result, digest};
use std::collections::BTreeSet;

/// A validated declaration, including whitespace and escape choices in S.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub(super) text: String,
    pub(super) root: Domain,
}

/// A field in declaration order. Optional membership is independent of nullability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// Exact decoded name.
    pub name: String,
    /// Whether a slot must be present.
    pub required: bool,
    /// Type of a present value.
    pub domain: Domain,
}

/// An admitted domain or constructor under the fixed mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Domain {
    /// Two truth values.
    Boolean,
    /// All mathematical integers within operational budgets.
    Integer,
    /// Inclusive integer endpoints.
    Range(Integer, Integer),
    /// Fractional decimal digits and inclusive coefficient endpoints.
    Scaled(u8, Integer, Integer),
    /// Fractions with a positive denominator.
    Rational,
    /// Unicode scalar sequences.
    Text,
    /// Distinct unordered state labels.
    Enum(Vec<String>),
    /// Finite byte sequences.
    Octets,
    /// Gregorian UTC seconds, years 0001 through 9999.
    Utc,
    /// Gregorian UTC milliseconds in the same years. The registered mapping
    /// has no such type, so only an embedded type expression declares it.
    Instant,
    /// Ordered finite lists, including the empty list.
    Sequence(Box<Self>),
    /// Named slots in schema order.
    Record(Vec<Field>),
    /// One selected labelled alternative.
    Choice(Vec<(String, Self)>),
    /// Null or a non-nullable payload.
    Nullable(Box<Self>),
}

/// Domain size, independent of the operational limits on an instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cardinality {
    /// Exact finite size.
    Finite(Integer),
    /// Countably infinite.
    Countable,
}

/// Mathematics vocabulary for the domain and its two directed maps.
/// Retain the declaration and path for parameters and type identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mapping {
    /// Domain or constructor IRI.
    pub domain: &'static str,
    /// Typed tree to mathematical value.
    pub outward: &'static str,
    /// Mathematical value to typed tree.
    pub inward: &'static str,
}

impl Declaration {
    /// Return the exact schema text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Return the lowercase SHA-256 pin of S.
    #[must_use]
    pub fn pin(&self) -> String {
        digest(self.text.as_bytes())
    }

    /// Select a nested declaration by zero-based child ordinals.
    /// Use zero for unary constructors and an empty path for the root.
    #[must_use]
    pub fn at(&self, path: &[usize]) -> Option<&Domain> {
        let mut current = &self.root;
        for &index in path {
            current = match current {
                Domain::Sequence(child) | Domain::Nullable(child) if index == 0 => child,
                Domain::Record(fields) => &fields.get(index)?.domain,
                Domain::Choice(cases) => &cases.get(index)?.1,
                _ => return None,
            };
        }
        Some(current)
    }
}

impl Domain {
    // Every admitted component has at least one possible value.
    fn infinite(&self) -> bool {
        match self {
            Self::Integer | Self::Rational | Self::Text | Self::Octets | Self::Sequence(_) => true,
            Self::Record(fields) => fields.iter().any(|field| field.domain.infinite()),
            Self::Choice(cases) => cases.iter().any(|(_, domain)| domain.infinite()),
            Self::Nullable(t) => t.infinite(),
            _ => false,
        }
    }

    /// Whether the registered mapping defines every component.
    fn registered(&self) -> bool {
        match self {
            Self::Instant => false,
            Self::Sequence(t) | Self::Nullable(t) => t.registered(),
            Self::Record(fields) => fields.iter().all(|field| field.domain.registered()),
            Self::Choice(cases) => cases.iter().all(|(_, domain)| domain.registered()),
            _ => true,
        }
    }

    /// Return the corresponding GMEOW mathematics terms, or `None` for a
    /// domain outside the registered mapping.
    #[must_use]
    pub const fn mapping(&self) -> Option<Mapping> {
        macro_rules! terms {
            ($stem:literal,$suffix:literal) => {
                Mapping {
                    domain: concat!("https://blackcatinformatics.ca/math/", $stem, $suffix),
                    outward: concat!("https://blackcatinformatics.ca/math/", $stem, "OutwardMap"),
                    inward: concat!("https://blackcatinformatics.ca/math/", $stem, "InwardMap"),
                }
            };
        }
        Some(match self {
            Self::Boolean => terms!("boolean", "Domain"),
            Self::Integer => terms!("unboundedInteger", "Domain"),
            Self::Range(..) => terms!("integerRange", "Domain"),
            Self::Scaled(..) => terms!("scaledDecimal", "Domain"),
            Self::Rational => terms!("reducedRational", "Domain"),
            Self::Text => terms!("scalarText", "Domain"),
            Self::Enum(_) => terms!("state", "Domain"),
            Self::Octets => terms!("octetString", "Domain"),
            Self::Utc => terms!("utcSecond", "Domain"),
            Self::Instant => return None,
            Self::Sequence(_) => terms!("sequence", "Constructor"),
            Self::Record(_) => terms!("record", "Constructor"),
            Self::Choice(_) => terms!("choice", "Constructor"),
            Self::Nullable(_) => terms!("nullable", "Constructor"),
        })
    }
}

fn array(value: &Json) -> Result<&[Json]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or(Error::Schema("expected array"))
}

fn name(value: &Json) -> Result<&str> {
    value
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or(Error::Schema("nonempty string required"))
}

impl Engine<'_, '_> {
    /// Admit the exact JSON declaration S, retaining its original bytes.
    ///
    /// # Errors
    /// Rejects unknown types, types outside the registered mapping, bad
    /// arities, duplicate names, invalid parameters,
    /// exhausted limits and cancellation.
    pub fn declare(&mut self, text: &str) -> Result<Declaration> {
        let root = self.embedded(text)?;
        if !root.registered() {
            return Err(Error::Schema("type outside the registered mapping"));
        }
        Ok(Declaration {
            text: text.to_owned(),
            root,
        })
    }

    /// Read the text of a type expression that another declaration embeds.
    /// Unlike [`Self::declare`] this admits [`Domain::Instant`].
    ///
    /// # Errors
    /// Refuses malformed text and every expression that [`Self::domain_from_json`] refuses.
    pub fn embedded(&mut self, text: &str) -> Result<Domain> {
        let raw = self.parse(text.as_bytes(), Some(Error::Schema("invalid schema JSON")))?;
        self.domain_from_json(&raw)
    }

    /// Check a type expression embedded in an already parsed JSON document.
    /// The enclosing reader must bound input bytes and reject duplicate names.
    /// Charge each domain visit and apply this engine's numeric and depth limits.
    /// An engine that charges its heap admits the storage of each part first.
    ///
    /// # Errors
    /// Refuses invalid schemas, excessive work, allocation failure and cancellation.
    pub fn domain_from_json(&mut self, value: &Json) -> Result<Domain> {
        self.domain(value, 1)
    }

    fn range(&mut self, lo: &Json, hi: &Json) -> Result<(Integer, Integer)> {
        let (lo, hi) = (name(lo)?, name(hi)?);
        // A number takes fewer octets than its digits.
        self.hold::<u8>(lo.len() + hi.len())?;
        let lower = self.bound(lo)?;
        let upper = self.bound(hi)?;
        if lower > upper {
            return Err(Error::Schema("reversed bounds"));
        }
        Ok((lower, upper))
    }

    fn domain(&mut self, value: &Json, depth: usize) -> Result<Domain> {
        self.visit()?;
        if depth > self.bounds.depth {
            return Err(Error::Limit("declaration depth"));
        }
        let (tag, args) = array(value)?
            .split_first()
            .ok_or(Error::Schema("empty declaration"))?;
        Ok(match (name(tag)?, args) {
            ("boolean", []) => Domain::Boolean,
            ("integer", []) => Domain::Integer,
            ("range", [lo, hi]) => {
                let (a, b) = self.range(lo, hi)?;
                Domain::Range(a, b)
            }
            ("scaled", [factor, lo, hi]) => {
                let text = name(factor)?;
                let scale = text
                    .parse::<u8>()
                    .ok()
                    .filter(|f| *f <= 38 && f.to_string() == text)
                    .ok_or(Error::Schema("invalid scale"))?;
                let (a, b) = self.range(lo, hi)?;
                Domain::Scaled(scale, a, b)
            }
            ("rational", []) => Domain::Rational,
            ("text", []) => Domain::Text,
            ("utc", []) => Domain::Utc,
            ("instant", []) => Domain::Instant,
            ("octets", []) => Domain::Octets,
            ("sequence", [t]) => {
                self.hold::<Domain>(1)?;
                Domain::Sequence(Box::new(self.domain(t, depth + 1)?))
            }
            ("nullable", [t]) => {
                self.hold::<Domain>(1)?;
                let t = self.domain(t, depth + 1)?;
                if matches!(t, Domain::Nullable(_)) {
                    return Err(Error::Schema("nested nullable"));
                }
                Domain::Nullable(Box::new(t))
            }
            (kind @ ("record" | "choice" | "enum"), [_, ..]) => self.named(kind, args, depth)?,
            _ => return Err(Error::Schema("unknown type or wrong arity")),
        })
    }

    fn named(&mut self, kind: &str, args: &[Json], depth: usize) -> Result<Domain> {
        let mut names = BTreeSet::new();
        let (mut labels, mut fields, mut choices) = (Vec::new(), Vec::new(), Vec::new());
        self.hold::<&str>(args.len())?;
        match kind {
            "enum" => {
                self.hold::<String>(args.len())?;
                labels.reserve_exact(args.len());
            }
            "record" => {
                self.hold::<Field>(args.len())?;
                fields.reserve_exact(args.len());
            }
            _ => {
                self.hold::<(String, Domain)>(args.len())?;
                choices.reserve_exact(args.len());
            }
        }
        for arg in args {
            self.visit()?;
            let (key, rest) = if kind == "enum" {
                (arg, &[][..])
            } else {
                array(arg)?
                    .split_first()
                    .ok_or(Error::Schema("empty component"))?
            };
            let key = name(key)?;
            // The index holds one entry for each name, in addition to the name itself.
            self.hold::<&str>(1)?;
            if !names.insert(key) {
                return Err(Error::Schema("duplicate label or name"));
            }
            self.hold::<u8>(key.len())?;
            match (kind, rest) {
                ("enum", []) => labels.push(key.to_owned()),
                ("record", [mode, t]) => {
                    let required = match name(mode)? {
                        "!" => true,
                        "?" => false,
                        _ => return Err(Error::Schema("invalid presence mode")),
                    };
                    fields.push(Field {
                        name: key.to_owned(),
                        required,
                        domain: self.domain(t, depth + 1)?,
                    });
                }
                ("choice", [t]) => choices.push((key.to_owned(), self.domain(t, depth + 1)?)),
                _ => return Err(Error::Schema("invalid component")),
            }
        }
        Ok(match kind {
            "enum" => Domain::Enum(labels),
            "record" => Domain::Record(fields),
            _ => Domain::Choice(choices),
        })
    }

    /// Compute the exact size of a declared domain at a structural path.
    ///
    /// # Errors
    /// Rejects a declaration outside the active limits, a missing path,
    /// a finite result exceeding the digit ceiling,
    /// exhaustion of the operation budget or cancellation.
    pub fn cardinality(&mut self, schema: &Declaration, path: &[usize]) -> Result<Cardinality> {
        let schema = self.declare(schema.text())?;
        let domain = schema.at(path).ok_or(Error::Schema("unknown path"))?;
        if domain.infinite() {
            self.visit()?;
            return Ok(Cardinality::Countable);
        }
        self.finite_size(domain).map(Cardinality::Finite)
    }

    fn finite_size(&mut self, domain: &Domain) -> Result<Integer> {
        self.visit()?;
        let result = match domain {
            Domain::Boolean => Integer::from(2),
            Domain::Enum(labels) => Integer::from(labels.len() as u64),
            Domain::Utc => Integer::from(3_652_059_u64 * 86_400),
            Domain::Range(lo, hi) | Domain::Scaled(_, lo, hi) => &(hi - lo) + &Integer::ONE,
            Domain::Record(fields) => {
                let mut product = Integer::ONE;
                for field in fields {
                    let mut n = self.finite_size(&field.domain)?;
                    if !field.required {
                        n = &n + &Integer::ONE;
                    }
                    product = &product * &n;
                    self.check_integer(&product)?;
                }
                product
            }
            Domain::Choice(cases) => {
                let mut sum = Integer::ZERO;
                for (_, item) in cases {
                    let n = self.finite_size(item)?;
                    sum = &sum + &n;
                }
                sum
            }
            Domain::Nullable(t) => {
                let n = self.finite_size(t)?;
                &n + &Integer::ONE
            }
            _ => return Err(Error::Schema("expected finite domain")),
        };
        self.check_integer(&result)?;
        Ok(result)
    }
}
