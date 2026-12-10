//! Shapes: the types collection entries are built from.
//!
//! Every collection item a hook reads or writes carries a [`Shape`]. A
//! reader's shape is what it requires; a writer's is what it provides.
//! The host checks at startup that each writer [`provides`] each reader,
//! [`check`]s every entry against its writer's shape, and [`project`]s
//! entries down to each reader's shape before delivery. See "Shapes" in
//! `spec/wire.md`.

use std::collections::BTreeMap;
use std::fmt;

use lsdocs_doctree::{LinkTarget, Node, Value};
use serde::{Deserialize, Serialize};

/// The shape of a value: a named type or a compound of shapes.
///
/// On the wire a named type is a string (`"string"`) and a compound a
/// one-key map (`{"list": "string"}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Shape {
    /// A type with a name and no parameters.
    Named(NamedShape),
    /// A type built from other shapes.
    Compound(CompoundShape),
}

/// A type with a name and no parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum NamedShape {
    /// A string.
    String,
    /// An integer.
    Integer,
    /// A floating-point number (an integer also fits).
    Float,
    /// `true` or `false`.
    Boolean,
    /// Any value; nothing inside it is checked. For data the user
    /// defines, such as a page's front matter.
    Any,
    /// A file: a path in the writer's stash (`{"stash": "<path>"}`) or
    /// bytes (`{"bytes": <bin>}`).
    File,
    /// A safe relative path in the output directory.
    #[serde(rename = "output-path")]
    OutputPath,
    /// A document's source path.
    Source,
    /// Where a link goes, as a link's `target` (document, anchor, label
    /// or external `url`).
    Target,
    /// Inline document-tree content: a list of nodes.
    Inline,
    /// Block document-tree content: a list of nodes.
    Blocks,
}

/// A type built from other shapes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CompoundShape {
    /// A list of values of one shape.
    List(Box<Shape>),
    /// A map from strings to values of one shape.
    Map(Box<Shape>),
    /// A map with named fields.
    Record(BTreeMap<String, Field>),
    /// One of these strings.
    Enum(Vec<String>),
}

/// A field of a record: a shape, or `{"optional": <shape>}` for a field
/// that may be missing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Field {
    /// A field that is always present.
    Required(Shape),
    /// A field that may be missing.
    Optional {
        /// The field's shape when present.
        optional: Shape,
    },
}

impl Field {
    /// The field's shape.
    pub fn shape(&self) -> &Shape {
        match self {
            Field::Required(shape) | Field::Optional { optional: shape } => shape,
        }
    }

    /// Whether the field may be missing.
    pub fn is_optional(&self) -> bool {
        matches!(self, Field::Optional { .. })
    }
}

impl From<NamedShape> for Shape {
    fn from(shape: NamedShape) -> Self {
        Shape::Named(shape)
    }
}

impl From<CompoundShape> for Shape {
    fn from(shape: CompoundShape) -> Self {
        Shape::Compound(shape)
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let json = serde_json::to_string(self).map_err(|_| fmt::Error)?;
        f.write_str(&json)
    }
}

/// Where and why a shape or value does not fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    /// Where, as the steps from the top: `record.<field>`, `list`, `map`
    /// (for shapes) or field names and indexes (for values); empty at the
    /// top.
    pub path: String,
    /// What does not fit.
    pub reason: String,
}

impl Mismatch {
    fn new(path: &[String], reason: impl Into<String>) -> Self {
        Self {
            path: path.join("."),
            reason: reason.into(),
        }
    }
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            f.write_str(&self.reason)
        } else {
            write!(f, "at `{}`: {}", self.path, self.reason)
        }
    }
}

impl std::error::Error for Mismatch {}

/// Whether a writer's shape provides everything a reader's requires.
///
/// Every field the reader requires is in the writer's shape with a
/// compatible type: equal, or for an `enum` a subset of the reader's
/// values; `list`, `map` and `record` compare element-wise. A field the
/// reader marks optional may be missing; one the writer marks optional
/// does not provide one the reader requires. A reader's `any` accepts any
/// writer shape; a writer's `any` provides only `any`. A writer's
/// `integer` provides a reader's `float`.
pub fn provides(writer: &Shape, reader: &Shape) -> Result<(), Mismatch> {
    provides_at(writer, reader, &mut Vec::new())
}

fn provides_at(writer: &Shape, reader: &Shape, path: &mut Vec<String>) -> Result<(), Mismatch> {
    use CompoundShape as C;
    use NamedShape as N;
    match (writer, reader) {
        (_, Shape::Named(N::Any)) => Ok(()),
        (Shape::Named(w), Shape::Named(r)) if w == r => Ok(()),
        (Shape::Named(N::Integer), Shape::Named(N::Float)) => Ok(()),
        (Shape::Compound(C::List(w)), Shape::Compound(C::List(r))) => {
            nested(path, "list", |path| provides_at(w, r, path))
        }
        (Shape::Compound(C::Map(w)), Shape::Compound(C::Map(r))) => {
            nested(path, "map", |path| provides_at(w, r, path))
        }
        (Shape::Compound(C::Enum(w)), Shape::Compound(C::Enum(r))) => {
            match w.iter().find(|v| !r.contains(v)) {
                Some(extra) => Err(Mismatch::new(
                    path,
                    format!("the writer may give `{extra}`, which the reader does not accept"),
                )),
                None => Ok(()),
            }
        }
        (Shape::Compound(C::Record(w)), Shape::Compound(C::Record(r))) => {
            for (name, reader_field) in r {
                path.push("record".into());
                path.push(name.clone());
                let result = match (w.get(name), reader_field) {
                    (None, Field::Optional { .. }) => Ok(()),
                    (None, Field::Required(_)) => Err(Mismatch::new(
                        path,
                        "the reader requires this field; the writer does not give it",
                    )),
                    (Some(Field::Optional { .. }), Field::Required(_)) => Err(Mismatch::new(
                        path,
                        "the reader requires this field; the writer may leave it out",
                    )),
                    (Some(writer_field), _) => {
                        provides_at(writer_field.shape(), reader_field.shape(), path)
                    }
                };
                path.truncate(path.len() - 2);
                result?;
            }
            Ok(())
        }
        _ => Err(Mismatch::new(
            path,
            format!("the writer gives {writer}; the reader requires {reader}"),
        )),
    }
}

fn nested<T>(
    path: &mut Vec<String>,
    step: &str,
    f: impl FnOnce(&mut Vec<String>) -> Result<T, Mismatch>,
) -> Result<T, Mismatch> {
    path.push(step.to_owned());
    let result = f(path);
    path.pop();
    result
}

/// Whether a value fits a shape.
///
/// Record fields the shape does not name are allowed (a writer may give
/// more than it declares; [`project`] drops them), and an optional field
/// may be `null`, as missing. `file` is a map
/// `{"stash": <string>}` or `{"bytes": <bytes>}`; `output-path` passes
/// [`is_safe_output_path`]; `source` is a string; `target` decodes as a
/// link target; `inline` and `blocks` decode as lists of nodes.
pub fn check(value: &Value, shape: &Shape) -> Result<(), Mismatch> {
    check_at(value, shape, &mut Vec::new())
}

fn check_at(value: &Value, shape: &Shape, path: &mut Vec<String>) -> Result<(), Mismatch> {
    use CompoundShape as C;
    use NamedShape as N;
    let expected = |what: &str| Err(Mismatch::new(path, format!("expected {what}")));
    match shape {
        Shape::Named(N::Any) => Ok(()),
        Shape::Named(N::String | N::Source) => {
            if value.is_string() {
                Ok(())
            } else {
                expected("a string")
            }
        }
        Shape::Named(N::Integer) => {
            if value.is_i64() || value.is_u64() {
                Ok(())
            } else {
                expected("an integer")
            }
        }
        Shape::Named(N::Float) => {
            if value.is_number() {
                Ok(())
            } else {
                expected("a number")
            }
        }
        Shape::Named(N::Boolean) => {
            if value.is_boolean() {
                Ok(())
            } else {
                expected("a boolean")
            }
        }
        Shape::Named(N::File) => {
            let ok = match value.as_object() {
                Some(map) if map.len() == 1 => match map.iter().next() {
                    Some((k, v)) if k == "stash" => v.is_string(),
                    Some((k, v)) if k == "bytes" => is_bytes(v),
                    _ => false,
                },
                _ => false,
            };
            if ok {
                Ok(())
            } else {
                expected("a file: {\"stash\": <path>} or {\"bytes\": <bytes>}")
            }
        }
        Shape::Named(N::OutputPath) => match value.as_str() {
            Some(p) if is_safe_output_path(p) => Ok(()),
            Some(p) => Err(Mismatch::new(
                path,
                format!("`{p}` is not a safe relative output path"),
            )),
            None => expected("an output path"),
        },
        Shape::Named(N::Target) => decodes::<LinkTarget>(value, path, "a link target"),
        Shape::Named(N::Inline | N::Blocks) => {
            decodes::<Vec<Node>>(value, path, "a list of document-tree nodes")
        }
        Shape::Compound(C::List(item)) => match value.as_array() {
            Some(items) => {
                for (i, v) in items.iter().enumerate() {
                    nested(path, &i.to_string(), |path| check_at(v, item, path))?;
                }
                Ok(())
            }
            None => expected("a list"),
        },
        Shape::Compound(C::Map(item)) => match value.as_object() {
            Some(map) => {
                for (k, v) in map {
                    nested(path, k, |path| check_at(v, item, path))?;
                }
                Ok(())
            }
            None => expected("a map"),
        },
        Shape::Compound(C::Record(fields)) => match value.as_object() {
            Some(map) => {
                for (name, field) in fields {
                    match map.get(name) {
                        Some(Value::Null) | None if field.is_optional() => {}
                        Some(v) => nested(path, name, |path| check_at(v, field.shape(), path))?,
                        None => {
                            return nested(path, name, |path| {
                                Err(Mismatch::new(path, "missing required field"))
                            });
                        }
                    }
                }
                Ok(())
            }
            None => expected("a record (map)"),
        },
        Shape::Compound(C::Enum(values)) => match value.as_str() {
            Some(s) if values.iter().any(|v| v == s) => Ok(()),
            _ => Err(Mismatch::new(
                path,
                format!("expected one of {}", values.join(", ")),
            )),
        },
    }
}

/// Bytes as they reach a JSON value: a list of integers 0 to 255.
fn is_bytes(value: &Value) -> bool {
    value.as_array().is_some_and(|items| {
        items
            .iter()
            .all(|b| b.as_u64().is_some_and(|b| b <= u64::from(u8::MAX)))
    })
}

fn decodes<T: serde::de::DeserializeOwned>(
    value: &Value,
    path: &[String],
    what: &str,
) -> Result<(), Mismatch> {
    T::deserialize(value)
        .map(|_| ())
        .map_err(|e| Mismatch::new(path, format!("expected {what}: {e}")))
}

/// A value reduced to a reader's shape: record fields the reader does not
/// name are dropped, at every level. Everything else is kept as is.
pub fn project(value: &Value, reader: &Shape) -> Value {
    use CompoundShape as C;
    match (reader, value) {
        (Shape::Compound(C::Record(fields)), Value::Object(map)) => Value::Object(
            map.iter()
                .filter_map(|(k, v)| fields.get(k).map(|f| (k.clone(), project(v, f.shape()))))
                .collect(),
        ),
        (Shape::Compound(C::List(item)), Value::Array(items)) => {
            Value::Array(items.iter().map(|v| project(v, item)).collect())
        }
        (Shape::Compound(C::Map(item)), Value::Object(map)) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), project(v, item)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

/// Whether a plugin-chosen output path stays inside the output directory:
/// relative, `/`-separated, with no empty, `.` or `..` segments, and no
/// `\` or `:`.
pub fn is_safe_output_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use serde_json::json;

    fn rec(fields: &[(&str, Field)]) -> Shape {
        CompoundShape::Record(
            fields
                .iter()
                .map(|(k, f)| ((*k).to_owned(), f.clone()))
                .collect(),
        )
        .into()
    }

    fn req(s: NamedShape) -> Field {
        Field::Required(s.into())
    }

    fn opt(s: NamedShape) -> Field {
        Field::Optional { optional: s.into() }
    }

    fn enum_of(values: &[&str]) -> Shape {
        CompoundShape::Enum(values.iter().map(|v| (*v).to_owned()).collect()).into()
    }

    fn reader_path_kind() -> Shape {
        rec(&[
            ("path", req(NamedShape::OutputPath)),
            ("kind", req(NamedShape::String)),
        ])
    }

    #[test]
    fn shapes_encode_as_documented() {
        let s = rec(&[
            ("path", req(NamedShape::OutputPath)),
            ("order", opt(NamedShape::Integer)),
        ]);
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(
            json,
            json!({"record": {"path": "output-path", "order": {"optional": "integer"}}})
        );
        assert_eq!(serde_json::from_value::<Shape>(json).unwrap(), s);
        let list: Shape = CompoundShape::List(Box::new(NamedShape::String.into())).into();
        assert_eq!(
            serde_json::to_value(&list).unwrap(),
            json!({"list": "string"})
        );
        assert_eq!(
            serde_json::to_value(enum_of(&["css", "js"])).unwrap(),
            json!({"enum": ["css", "js"]})
        );
        assert!(serde_json::from_value::<Shape>(json!("no-such-type")).is_err());
        assert!(serde_json::from_value::<Shape>(json!({"tuple": []})).is_err());
    }

    #[test]
    fn superset_writer_provides_reader() {
        let reader = reader_path_kind();
        let writer = rec(&[
            ("path", req(NamedShape::OutputPath)),
            ("kind", req(NamedShape::String)),
            ("order", req(NamedShape::Integer)),
        ]);
        assert!(provides(&writer, &reader).is_ok());
        assert_eq!(provides(&reader, &writer).unwrap_err().path, "record.order");
    }

    #[test]
    fn optional_writer_field_does_not_provide_required_reader_field() {
        let reader = reader_path_kind();
        let writer = rec(&[
            ("path", req(NamedShape::OutputPath)),
            ("kind", opt(NamedShape::String)),
        ]);
        assert_eq!(provides(&writer, &reader).unwrap_err().path, "record.kind");
        let lenient = rec(&[
            ("path", req(NamedShape::OutputPath)),
            ("kind", opt(NamedShape::String)),
            ("order", opt(NamedShape::Integer)),
        ]);
        assert!(provides(&writer, &lenient).is_ok());
        assert!(provides(&reader, &lenient).is_ok());
    }

    #[test]
    fn enum_writer_must_be_subset() {
        assert!(provides(&enum_of(&["css"]), &enum_of(&["css", "js"])).is_ok());
        assert!(provides(&enum_of(&["css", "js"]), &enum_of(&["css"])).is_err());
    }

    #[test]
    fn any_rules() {
        let any: Shape = NamedShape::Any.into();
        let string: Shape = NamedShape::String.into();
        assert!(provides(&NamedShape::Integer.into(), &any).is_ok());
        assert!(provides(&any, &string).is_err());
        assert!(provides(&any, &any).is_ok());
    }

    #[test]
    fn nested_mismatches_name_their_path() {
        let writer = rec(&[(
            "items",
            Field::Required(CompoundShape::List(Box::new(NamedShape::String.into())).into()),
        )]);
        let reader = rec(&[(
            "items",
            Field::Required(CompoundShape::List(Box::new(NamedShape::Integer.into())).into()),
        )]);
        let err = provides(&writer, &reader).unwrap_err();
        assert_eq!(err.path, "record.items.list");
        assert!(err.to_string().contains("\"string\""), "{err}");
        assert!(provides(&NamedShape::Integer.into(), &NamedShape::Float.into()).is_ok());
        assert!(provides(&NamedShape::Float.into(), &NamedShape::Integer.into()).is_err());
    }

    #[test]
    fn project_drops_unnamed_fields() {
        let v = json!({"path": "a.css", "kind": "css", "order": 2});
        assert_eq!(
            project(&v, &reader_path_kind()),
            json!({"path": "a.css", "kind": "css"})
        );
        let nested = rec(&[(
            "assets",
            Field::Required(CompoundShape::List(Box::new(reader_path_kind())).into()),
        )]);
        assert_eq!(
            project(&json!({"assets": [v], "x": 1}), &nested),
            json!({"assets": [{"path": "a.css", "kind": "css"}]})
        );
        let any_value = json!({"a": {"b": 1}});
        assert_eq!(project(&any_value, &NamedShape::Any.into()), any_value);
    }

    #[test]
    fn check_rejects_unsafe_output_path() {
        let shape: Shape = NamedShape::OutputPath.into();
        assert!(check(&json!("_assets/a.css"), &shape).is_ok());
        assert!(check(&json!("../x"), &shape).is_err());
        assert!(check(&json!(1), &shape).is_err());
    }

    #[test]
    fn check_values() {
        let shape = rec(&[
            ("path", req(NamedShape::OutputPath)),
            ("kind", Field::Required(enum_of(&["css", "js"]))),
            ("order", opt(NamedShape::Integer)),
        ]);
        assert!(
            check(
                &json!({"path": "a.css", "kind": "css", "extra": true}),
                &shape
            )
            .is_ok()
        );
        assert_eq!(
            check(&json!({"path": "a.css", "kind": "png"}), &shape)
                .unwrap_err()
                .path,
            "kind"
        );
        assert_eq!(
            check(&json!({"kind": "css"}), &shape).unwrap_err().path,
            "path"
        );
        assert!(check(&json!({"path": "a", "kind": "js", "order": 1.5}), &shape).is_err());
        assert!(check(&json!({"path": "a", "kind": "js", "order": null}), &shape).is_ok());
        assert!(check(&json!({"path": null, "kind": "js"}), &shape).is_err());
        let file: Shape = NamedShape::File.into();
        assert!(check(&json!({"stash": "i/a.svg"}), &file).is_ok());
        assert!(check(&json!({"bytes": [0, 255]}), &file).is_ok());
        assert!(check(&json!({"bytes": [256]}), &file).is_err());
        assert!(check(&json!({"stash": "a", "bytes": []}), &file).is_err());
        let target: Shape = NamedShape::Target.into();
        assert!(check(&json!({"url": "https://example.com"}), &target).is_ok());
        assert!(check(&json!("x"), &target).is_err());
        let inline: Shape = NamedShape::Inline.into();
        assert!(check(&json!([{"type": "text", "value": "a"}]), &inline).is_ok());
        assert!(check(&json!([{"type": "nope"}]), &inline).is_err());
        let float: Shape = NamedShape::Float.into();
        assert!(check(&json!(1), &float).is_ok());
    }

    #[test]
    fn output_paths_stay_inside_the_output_dir() {
        for ok in ["sitemap.xml", "a/b.json"] {
            assert!(is_safe_output_path(ok), "{ok}");
        }
        for bad in [
            "",
            "/etc/x",
            "../x",
            "a/../../x",
            "a//b",
            "./x",
            "C:/x",
            "a\\b",
        ] {
            assert!(!is_safe_output_path(bad), "{bad}");
        }
    }
}
