//! Generates the JSON Schemas in `schema/` and the golden fixtures in
//! `fixtures/`.
//!
//! Every fixture is written twice from the same example value: as
//! MessagePack (`.msgpack`) and as JSON (`.json`). `nur test fixtures` decodes
//! the MessagePack with nushell's own decoder and checks it matches the JSON,
//! which catches structs accidentally encoded as positional arrays.
//!
//! The `generated_files_are_up_to_date` test fails when the checked-in files
//! differ from what this crate generates.

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use lsdocs_config::ConfigFile;
use lsdocs_doctree::Document;
use lsdocs_protocol::{Notification, Request, msgpack, notification, request};
use schemars::JsonSchema;
use serde::{Serialize, de::DeserializeOwned};

mod examples;

/// Directories whose contents this crate owns, relative to the workspace root.
pub const MANAGED_DIRS: [&str; 2] = ["schema", "fixtures"];

/// A file to generate.
#[derive(Debug)]
pub struct Output {
    /// Path relative to the workspace root, with `/` separators.
    pub path: String,
    /// File contents.
    pub bytes: Vec<u8>,
}

/// The workspace root.
pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The files generated so far, and what failed to generate.
#[derive(Default)]
struct Outputs {
    files: Vec<Output>,
    errors: Vec<String>,
}

impl Outputs {
    fn push(&mut self, path: impl Into<String>, bytes: Result<Vec<u8>, String>) {
        let path = path.into();
        match bytes {
            Ok(bytes) => self.files.push(Output { path, bytes }),
            Err(e) => self.errors.push(format!("{path}: {e}")),
        }
    }
}

/// Every generated file.
pub fn outputs() -> io::Result<Vec<Output>> {
    let mut out = Outputs::default();

    schema::<Document>(&mut out, "schema/doctree/document.json");
    schema::<ConfigFile>(&mut out, "schema/config/lsdocs.toml.json");
    fixture(&mut out, "fixtures/doctree/document", &examples::document());

    let ex = examples::Messages::new();
    request::<request::Initialize>(&mut out, ex.initialize_params, ex.initialize_result);
    request::<request::Shutdown>(&mut out, (), ());
    request::<request::Parse>(&mut out, ex.parse_params, ex.parse_result);
    request::<request::HookDocument>(&mut out, ex.hook_document_params, ex.hook_document_result);
    request::<request::HookProject>(&mut out, ex.hook_project_params, ex.hook_project_result);
    request::<request::Collection>(&mut out, ex.collection_params, ());
    request::<request::Render>(&mut out, ex.render_params, ex.render_result);
    request::<request::HostParse>(&mut out, ex.host_parse_params, ex.host_parse_result);
    request::<request::Draw>(&mut out, ex.draw_params, ex.draw_result.clone());
    request::<request::HostRender>(&mut out, ex.host_render_params, ex.draw_result);
    request::<request::Command>(&mut out, ex.command_params, ex.command_result);
    notification::<notification::Initialized>(&mut out, ex.initialized);
    notification::<notification::Exit>(&mut out, ());
    notification::<notification::Cancel>(&mut out, ex.cancel);
    notification::<notification::Log>(&mut out, ex.log);
    notification::<notification::Progress>(&mut out, ex.progress);
    notification::<notification::Diagnostics>(&mut out, ex.diagnostics);

    if out.errors.is_empty() {
        Ok(out.files)
    } else {
        Err(io::Error::other(out.errors.join("\n")))
    }
}

/// Writes every output and deletes stale files in the managed directories.
/// Returns how many files were written.
pub fn write(root: &Path) -> io::Result<usize> {
    let outputs = outputs()?;
    for output in &outputs {
        let path = root.join(&output.path);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, &output.bytes)?;
    }
    for extra in extra_files(root, &outputs)? {
        fs::remove_file(root.join(extra))?;
    }
    Ok(outputs.len())
}

/// Paths (relative to `root`) of generated files that are missing, differ,
/// or should no longer exist.
pub fn stale(root: &Path) -> io::Result<Vec<String>> {
    let outputs = outputs()?;
    let mut stale = Vec::new();
    for output in &outputs {
        match fs::read(root.join(&output.path)) {
            Ok(bytes) if bytes == output.bytes => {}
            Ok(_) => stale.push(output.path.clone()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => stale.push(output.path.clone()),
            Err(e) => return Err(e),
        }
    }
    stale.extend(extra_files(root, &outputs)?);
    Ok(stale)
}

fn extra_files(root: &Path, outputs: &[Output]) -> io::Result<Vec<String>> {
    let expected: BTreeSet<&str> = outputs.iter().map(|o| o.path.as_str()).collect();
    let mut extra = Vec::new();
    for dir in MANAGED_DIRS {
        for path in walk(&root.join(dir))? {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let rel = rel.to_string_lossy().replace('\\', "/");
            if !expected.contains(rel.as_str()) {
                extra.push(rel);
            }
        }
    }
    Ok(extra)
}

fn walk(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(files),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let path = entry?.path();
        if path.is_dir() {
            files.extend(walk(&path)?);
        } else {
            files.push(path);
        }
    }
    Ok(files)
}

/// File stem for a method name: `hook/document` -> `hook.document`,
/// `$/cancel` -> `cancel`.
fn stem(method: &str) -> String {
    method.trim_start_matches("$/").replace('/', ".")
}

fn pretty_json<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, String> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn schema<T: JsonSchema>(out: &mut Outputs, path: &str) {
    out.push(path, pretty_json(&schemars::schema_for!(T)));
}

/// Adds `<base>.msgpack` and `<base>.json` for `value`, after checking the
/// MessagePack decodes back to the same value.
fn fixture<T>(out: &mut Outputs, base: &str, value: &T)
where
    T: Serialize + DeserializeOwned + PartialEq + Debug,
{
    let round_trip = || {
        let bytes = msgpack::encode(value).map_err(|e| e.to_string())?;
        let decoded: T = msgpack::decode(&bytes).map_err(|e| e.to_string())?;
        if &decoded != value {
            return Err(format!("does not round-trip: {decoded:?}"));
        }
        Ok(bytes)
    };
    out.push(format!("{base}.msgpack"), round_trip());
    out.push(format!("{base}.json"), pretty_json(value));
}

/// Schema and fixture for a message part, skipped when it is `()`.
fn part<T>(out: &mut Outputs, base: &str, value: &T)
where
    T: Serialize + DeserializeOwned + PartialEq + Debug + JsonSchema,
{
    if serde_json::to_value(value).is_ok_and(|v| v.is_null()) {
        return;
    }
    schema::<T>(out, &format!("schema/protocol/{base}.json"));
    fixture(out, &format!("fixtures/protocol/{base}"), value);
}

fn request<R>(out: &mut Outputs, params: R::Params, result: R::Result)
where
    R: Request,
    R::Params: PartialEq + Debug + JsonSchema,
    R::Result: PartialEq + Debug + JsonSchema,
{
    let stem = stem(R::METHOD);
    part(out, &format!("{stem}.params"), &params);
    part(out, &format!("{stem}.result"), &result);
}

fn notification<N>(out: &mut Outputs, params: N::Params)
where
    N: Notification,
    N::Params: PartialEq + Debug + JsonSchema,
{
    part(out, &format!("{}.params", stem(N::METHOD)), &params);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn generated_files_are_up_to_date() {
        let stale = stale(&workspace_root()).unwrap();
        assert!(
            stale.is_empty(),
            "generated files are out of date; run `nur gen`:\n  {}",
            stale.join("\n  ")
        );
    }

    #[test]
    fn example_document_covers_every_node_kind() {
        let kinds: BTreeSet<String> = examples::document()
            .descendants()
            .map(|n| n.kind().into_owned())
            .collect();
        let expected: BTreeSet<String> = [
            "section",
            "heading",
            "paragraph",
            "list",
            "list_item",
            "block_quote",
            "code_block",
            "table",
            "table_row",
            "table_cell",
            "thematic_break",
            "raw",
            "text",
            "emphasis",
            "strong",
            "subscript",
            "superscript",
            "inline_code",
            "link",
            "image",
            "line_break",
            "admonition",
            "definition_list",
            "definition_term",
            "definition_description",
            "footnote_reference",
            "footnote_definition",
            "math",
            "figure",
            "caption",
            "anchor",
            "pending_reference",
            "custom:admonition",
            "directive:versionadded",
            "role:option",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(kinds, expected);
    }

    #[test]
    fn method_stems() {
        assert_eq!(stem("hook/project"), "hook.project");
        assert_eq!(stem("hook/document"), "hook.document");
        assert_eq!(stem("$/cancel"), "cancel");
        assert_eq!(stem("parse"), "parse");
    }

    #[test]
    fn old_transform_methods_are_not_generated() {
        let paths: Vec<String> = outputs().unwrap().into_iter().map(|o| o.path).collect();
        assert!(
            paths
                .iter()
                .any(|p| p == "schema/protocol/hook.document.params.json")
        );
        assert!(paths.iter().all(|p| !p.contains("transform")));
    }
}
