//! Message and capability types for the lsdocs plugin protocol.
//!
//! The host and plugins exchange requests and notifications. Each one is a
//! marker type implementing [`Request`] or [`Notification`], which ties the
//! method name to its parameter and result types; see [`request`] and
//! [`notification`]. How messages are framed and sent is up to the `rpc`
//! crate; this crate only defines what is inside them.
//!
//! ## Lifecycle
//!
//! 1. Host -> plugin: [`request::Initialize`]; the plugin answers with its
//!    [`Capabilities`].
//! 2. Host -> plugin: [`notification::Initialized`].
//! 3. Phase requests, as the plugin's capabilities allow:
//!    [`request::Parse`], then [`request::HookDocument`] and
//!    [`request::HookProject`] in the order of the hook graph (with
//!    [`request::Export`] handing over exported values), then
//!    [`request::Render`].
//! 4. Host -> plugin: [`request::Shutdown`], then [`notification::Exit`].
//!
//! Plugins may send [`notification::Log`], [`notification::Progress`] and
//! [`notification::Diagnostics`] at any time after initialization.
//!
//! ## Encoding
//!
//! Messages are MessagePack. Use [`msgpack::encode`] and [`msgpack::decode`],
//! which write structs as maps (never positional arrays) so that fields can be
//! added without breaking plugins in other languages. Field names are
//! `snake_case`; optional fields are omitted when empty; unknown fields are
//! ignored.

use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub use lsdocs_doctree as doctree;
use lsdocs_doctree::{Document, Metadata, Span, Value};

/// Protocol version spoken by this crate: `MAJOR.MINOR`, with `-rc.N` for
/// a release candidate. See [`compatible`] and "Versions" in
/// `spec/wire.md`.
pub const PROTOCOL_VERSION: &str = "1.0-rc.2";

/// Whether peers speaking protocol versions `a` and `b` can talk: the same
/// major version, and, if either is a release candidate, the very same
/// version. Minor versions only add things older peers can ignore.
pub fn compatible(a: &str, b: &str) -> bool {
    let major = |v: &str| v.split(['.', '-']).next().map(str::to_owned);
    let prerelease = |v: &str| v.contains('-');
    if prerelease(a) || prerelease(b) {
        return a == b;
    }
    major(a).is_some_and(|m| !m.is_empty() && major(b) == Some(m))
}

/// A request: a message that expects a response.
pub trait Request {
    /// Method name on the wire.
    const METHOD: &'static str;
    /// Parameters sent with the request.
    type Params: Serialize + DeserializeOwned;
    /// Value returned on success.
    type Result: Serialize + DeserializeOwned;
}

/// A notification: a message with no response.
pub trait Notification {
    /// Method name on the wire.
    const METHOD: &'static str;
    /// Parameters sent with the notification.
    type Params: Serialize + DeserializeOwned;
}

/// Requests, as marker types.
pub mod request {
    use super::*;

    macro_rules! requests {
        ($( $(#[$m:meta])* $name:ident = $method:literal, $params:ty => $result:ty; )*) => {$(
            $(#[$m])*
            #[derive(Debug)]
            pub enum $name {}
            impl Request for $name {
                const METHOD: &'static str = $method;
                type Params = $params;
                type Result = $result;
            }
        )*};
    }

    requests! {
        /// Host -> plugin. Starts the session and exchanges capabilities.
        Initialize = "initialize", InitializeParams => InitializeResult;
        /// Host -> plugin. Asks the plugin to finish outstanding work; it
        /// should then expect [`notification::Exit`](super::notification::Exit).
        Shutdown = "shutdown", () => ();
        /// Host -> plugin. Parses one source file into a document.
        Parse = "parse", ParseParams => ParseResult;
        /// Host -> plugin. Runs a document-scope hook the plugin declared
        /// in [`Capabilities::hooks`] on one document.
        HookDocument = "hook/document", HookDocumentParams => HookDocumentResult;
        /// Host -> plugin. Runs a project-scope hook the plugin declared in
        /// [`Capabilities::hooks`], once per build.
        HookProject = "hook/project", HookProjectParams => HookProjectResult;
        /// Host -> plugin. Hands a plugin the value another plugin's
        /// project-scope hook exported under `name`.
        Export = "export", ExportParams => ();
        /// Host -> plugin. Renders one document to an output format.
        Render = "render", RenderParams => RenderResult;
        /// Plugin -> host. Parses a piece of text with the parser that
        /// takes files of an extension, e.g. a doc comment written in
        /// Markdown, while the plugin works on a request. The result is not
        /// normalized.
        HostParse = "host/parse", HostParseParams => ParseResult;
    }
}

/// Notifications, as marker types.
pub mod notification {
    use super::*;

    macro_rules! notifications {
        ($( $(#[$m:meta])* $name:ident = $method:literal, $params:ty; )*) => {$(
            $(#[$m])*
            #[derive(Debug)]
            pub enum $name {}
            impl Notification for $name {
                const METHOD: &'static str = $method;
                type Params = $params;
            }
        )*};
    }

    notifications! {
        /// Host -> plugin. Sent after the initialize response; phase requests
        /// may follow.
        Initialized = "initialized", ();
        /// Host -> plugin. The plugin should exit now.
        Exit = "exit", ();
        /// Either direction. Cancels an in-flight request.
        Cancel = "$/cancel", CancelParams;
        /// Plugin -> host. A log line.
        Log = "log", LogParams;
        /// Plugin -> host. Progress on long-running work.
        Progress = "progress", ProgressParams;
        /// Plugin -> host. Diagnostics not tied to a particular response.
        Diagnostics = "diagnostics", DiagnosticsParams;
    }
}

// ---------------------------------------------------------------------------
// Initialize
// ---------------------------------------------------------------------------

/// Name and version of a program taking part in the protocol.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ProgramInfo {
    /// Program name.
    pub name: String,
    /// Program version.
    pub version: String,
}

/// The project being built: the directory holding `lsdocs.toml`, its
/// sources and their files.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ProjectInfo {
    /// The project's name (`[project] name`), e.g. for an inventory of
    /// its objects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The version of what the project documents (`[project] version`),
    /// e.g. `"2.1"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Absolute path of the project directory (where `lsdocs.toml` is).
    /// Resolve relative paths from plugin settings against this, not the
    /// process's working directory: builtin plugins run inside the host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// Absolute path of the source directory, which document `source`
    /// paths are relative to (e.g. for parsers that read included files).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_dir: Option<String>,
    /// Every file under the source directory (documents and static assets
    /// alike), relative to it with `/` separators, sorted. Lets transformers
    /// check links to files that are not documents, such as images.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// What the rendered site is, e.g. for building links.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SiteInfo {
    /// Site title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// URL or path prefix the site is served from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

/// Parameters of [`request::Initialize`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InitializeParams {
    /// Protocol version the host speaks, e.g. `"1.0"`.
    pub protocol_version: String,
    /// The host.
    pub host: ProgramInfo,
    /// The project being built.
    #[serde(default)]
    pub project: ProjectInfo,
    /// The site the project renders to.
    #[serde(default)]
    pub site: SiteInfo,
    /// Where the plugin's settings are.
    #[serde(default)]
    pub config: ConfigInfo,
}

/// Where a plugin's settings are: the project's `.config/` directory, whose
/// layout is the plugin's business (the recommended one is
/// `<vendor>/<name>/`), and the plugin's name in the project config.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ConfigInfo {
    /// Absolute path of `.config/` (next to `lsdocs.toml`), whether or
    /// not it exists.
    #[serde(default)]
    pub dir: String,
    /// The plugin's name in the project config (`name = "..."`), so that two
    /// instances of a plugin can keep separate settings.
    #[serde(default)]
    pub name: String,
}

/// Result of [`request::Initialize`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InitializeResult {
    /// Protocol version the plugin speaks. The host ends the session if it
    /// is not [`compatible`] with its own.
    pub protocol_version: String,
    /// The plugin.
    pub plugin: ProgramInfo,
    /// What the plugin can do.
    pub capabilities: Capabilities,
    /// The files the plugin read its settings from, relative to
    /// `.config/` (or absolute), including ones it looked for and did not
    /// find. The host digests them into the plugin's cache keys, so a
    /// change to one (or creating one) is a change of settings, and
    /// `lsdocs serve` restarts the plugins when one changes. Other files
    /// the settings name and the plugin reads at startup (a theme
    /// directory's), and directories, may be listed too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub config_files: Vec<String>,
}

/// What a plugin can do. A phase the plugin does not support is omitted.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Capabilities {
    /// Present if the plugin handles [`request::Parse`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse: Option<ParseCapability>,
    /// Present if the plugin handles [`request::Render`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render: Option<RenderCapability>,
    /// Most requests the plugin can work on at once; omitted means no
    /// limit. Python plugins report 1 because of the GIL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrency: Option<u32>,
    /// Present if the plugin's results may be cached: they depend only on
    /// the request, the project settings, the plugin's name, version and
    /// options, and this key. A plugin that reads anything else (say, a
    /// template file its options name) puts a digest of it in the key, so
    /// the cache is invalidated when that changes. Omitted means never
    /// cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<String>,
    /// Hooks the plugin runs in the build graph.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<HookDecl>,
    /// Node kinds, directives and roles the plugin defines. The host
    /// passes the resolved directives and roles to parsers
    /// ([`ParseParams::syntax`]), which turn them into `custom` nodes.
    #[serde(default, skip_serializing_if = "Defines::is_empty")]
    pub defines: Defines,
}

/// Syntax extensions: directives and roles that plugins give meaning to.
///
/// Parsers read them with their format's syntax (in reStructuredText,
/// `.. name:: argument` and `` :name:`text` ``; in Markdown, MyST's
/// ```` ```{name} argument ```` fences and `` {name}`text` ``) and make
/// format-neutral nodes of them; see "Syntax extensions" in
/// `spec/wire.md` for the shape.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Syntax {
    /// Block-level directives.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub directives: Vec<DirectiveSyntax>,
    /// Inline roles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<RoleSyntax>,
}

impl Syntax {
    /// Whether there are neither directives nor roles.
    pub fn is_empty(&self) -> bool {
        self.directives.is_empty() && self.roles.is_empty()
    }

    /// The directive called `name`, if declared.
    pub fn directive(&self, name: &str) -> Option<&DirectiveSyntax> {
        self.directives.iter().find(|d| d.name == name)
    }

    /// The declaration of the role called `name`: its own, else a domain
    /// pattern covering it (see [`RoleSyntax::name`]).
    pub fn role(&self, name: &str) -> Option<&RoleSyntax> {
        self.roles
            .iter()
            .find(|r| r.name == name)
            .or_else(|| self.roles.iter().find(|r| r.matches(name)))
    }

    /// Whether a role called `name` is declared, by name or by a domain
    /// pattern.
    pub fn has_role(&self, name: &str) -> bool {
        self.role(name).is_some()
    }
}

/// A directive: what it accepts, so parsers can split its parts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DirectiveSyntax {
    /// The directive's name, in lower case, e.g. `"versionadded"`.
    pub name: String,
    /// How many arguments it requires.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub required_arguments: u32,
    /// How many more arguments it accepts.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub optional_arguments: u32,
    /// Whether the last argument may contain whitespace (it takes the rest
    /// of the argument text).
    #[serde(default, skip_serializing_if = "is_false")]
    pub final_argument_whitespace: bool,
    /// How the argument is read.
    #[serde(default, skip_serializing_if = "ArgumentSyntax::is_text")]
    pub argument: ArgumentSyntax,
    /// The options it accepts, by name.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub options: std::collections::BTreeMap<String, OptionSyntax>,
    /// What its content is.
    #[serde(default, skip_serializing_if = "ContentSyntax::is_none")]
    pub content: ContentSyntax,
}

/// How a directive's argument is read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ArgumentSyntax {
    /// Plain text, kept as written.
    #[default]
    Text,
    /// Inline markup, parsed as well as kept as text.
    Inline,
}

impl ArgumentSyntax {
    fn is_text(&self) -> bool {
        *self == Self::Text
    }
}

/// What a directive option takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum OptionSyntax {
    /// No value.
    Flag,
    /// A value, which may be empty.
    #[default]
    Value,
    /// A value that must not be empty.
    Required,
}

/// What a directive's content is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ContentSyntax {
    /// The directive takes no content.
    #[default]
    None,
    /// Block markup, parsed into the node's children.
    Blocks,
    /// Text kept as written (code, a list of document names, ...).
    Text,
}

impl ContentSyntax {
    fn is_none(&self) -> bool {
        *self == Self::None
    }
}

/// A role: inline text with a name, e.g. `` :kbd:`Ctrl+C` ``.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RoleSyntax {
    /// The role's name, in lower case, e.g. `"kbd"`; or `"<domain>:*"`,
    /// e.g. `"py:*"`, for every role of a domain (`py:func`, `py:class`,
    /// ...) not declared by name.
    pub name: String,
}

impl RoleSyntax {
    /// Whether this declares the role called `name`: the same name, or a
    /// role of the domain a `<domain>:*` pattern names.
    pub fn matches(&self, name: &str) -> bool {
        if self.name == name {
            return true;
        }
        match self.name.strip_suffix(":*") {
            Some(domain) if !domain.is_empty() => name
                .strip_prefix(domain)
                .and_then(|rest| rest.strip_prefix(':'))
                .is_some_and(|role| !role.is_empty()),
            _ => false,
        }
    }
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// An empty JSON object, `{}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Empty {}

/// A piece of build data a hook reads or writes. Encoded as a one-key map,
/// e.g. `{"node": "section"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Data {
    /// Nodes of a kind (e.g. `"heading"` or `"custom:mermaid"`).
    Node(String),
    /// A document metadata key.
    Metadata(String),
    /// A named export of a project-scope hook.
    Export(String),
    /// The set of documents itself.
    Documents(Empty),
    /// Anything.
    Any(Empty),
}

impl Data {
    /// Whether `name` is a valid export name: non-empty, ASCII letters,
    /// digits, `-`, `_` and `.`.
    pub fn is_valid_export_name(name: &str) -> bool {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    }
}

/// What a hook is run on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Once per document.
    Document,
    /// Once per project.
    Project,
}

/// The phase of the build a hook runs in; stages run in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Shapes the document tree.
    Structure,
    /// Resolves references and collects project data.
    Resolve,
    /// Adds to the resolved documents.
    Decorate,
    /// Puts together what rendering needs.
    Assemble,
}

/// A hook a plugin runs in the build graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookDecl {
    /// The hook's id, unique within the plugin.
    pub id: String,
    /// What the hook is run on.
    pub scope: Scope,
    /// The phase it runs in.
    pub stage: Stage,
    /// What it reads; omitted means anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<Vec<Data>>,
    /// What it writes; omitted means anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writes: Option<Vec<Data>>,
    /// Hooks that must run after this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<String>,
    /// Hooks that must run before this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
}

impl HookDecl {
    /// What the hook reads; `[any]` if it did not say.
    pub fn reads(&self) -> Vec<Data> {
        self.reads
            .clone()
            .unwrap_or_else(|| vec![Data::Any(Empty {})])
    }

    /// What the hook writes; `[any]` if it did not say.
    pub fn writes(&self) -> Vec<Data> {
        self.writes
            .clone()
            .unwrap_or_else(|| vec![Data::Any(Empty {})])
    }

    /// The node kinds the hook reads.
    pub fn node_filter(&self) -> Vec<&str> {
        self.reads
            .iter()
            .flatten()
            .filter_map(|d| match d {
                Data::Node(kind) => Some(kind.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// A node kind a plugin defines.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NodeDefinition {
    /// The kind, e.g. `"custom:admonition"`.
    pub name: String,
    /// Whether this replaces another plugin's definition of the same name.
    #[serde(rename = "override", default, skip_serializing_if = "is_false")]
    pub is_override: bool,
}

/// A syntax declaration with the flag that it overrides another plugin's.
/// On the wire the flag sits beside the declaration's own fields.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Definition<T> {
    /// The declaration.
    #[serde(flatten)]
    pub syntax: T,
    /// Whether this replaces another plugin's definition of the same name.
    #[serde(rename = "override", default, skip_serializing_if = "is_false")]
    pub is_override: bool,
}

/// What a plugin defines.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Defines {
    /// Node kinds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<NodeDefinition>,
    /// Block-level directives.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub directives: Vec<Definition<DirectiveSyntax>>,
    /// Inline roles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<Definition<RoleSyntax>>,
}

impl Defines {
    /// Whether nothing is defined.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.directives.is_empty() && self.roles.is_empty()
    }
}

/// Parsing capability.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ParseCapability {
    /// File extensions handled, without the dot, e.g. `["md", "markdown"]`.
    pub extensions: Vec<String>,
}

/// Rendering capability.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderCapability {
    /// Output formats produced, e.g. `["html"]`.
    pub formats: Vec<String>,
}

fn is_false(value: &bool) -> bool {
    !value
}

// ---------------------------------------------------------------------------
// Phases
// ---------------------------------------------------------------------------

/// Parameters of [`request::Parse`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ParseParams {
    /// Path of the file relative to the source directory, with `/`
    /// separators. Becomes the document's `source`.
    pub source: String,
    /// The file's text.
    pub text: String,
    /// The directives and roles plugins declared ([`Capabilities::defines`]),
    /// for parsers that support syntax extensions. Sent for fragments too.
    #[serde(default, skip_serializing_if = "Syntax::is_empty")]
    pub syntax: Syntax,
    /// Present when `text` is a piece of a document rather than a whole
    /// file (sent through [`request::HostParse`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fragment: Option<Fragment>,
    /// Where `text` really comes from, when that is not `source`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

/// A request to parse a piece of a document. The result's
/// `document.children` are the nodes, to be inserted where the text was;
/// the document's metadata is not read. The host does not normalize a
/// fragment's ids or link targets: that happens on the document it ends up
/// in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Fragment {
    /// What kind of nodes to return.
    #[serde(default)]
    pub context: FragmentContext,
}

/// What kind of nodes a fragment parse returns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FragmentContext {
    /// Block nodes. Headings make sections as in a document; they nest
    /// under the section the fragment is inserted into.
    #[default]
    Block,
    /// Inline nodes only. A parser that only makes blocks returns the
    /// children of the one paragraph it made.
    Inline,
}

/// Where parsed text comes from, for diagnostics: a file other than the
/// document being parsed (an included file, a doc comment's source file),
/// or a place inside it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Origin {
    /// The file the text comes from, as a [`Diagnostic`]'s `source` names
    /// it: relative to the source directory, or absolute for a file outside
    /// it (a doc comment's source file). Diagnostics about the text name it
    /// as their `source`.
    pub source: String,
    /// Byte offset of the text in `source`. Diagnostic spans are this plus
    /// the span in the text; node spans stay relative to the text.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset: u32,
}

/// Parameters of [`request::HostParse`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HostParseParams {
    /// The extension of the files whose parser should parse the text,
    /// without the dot, e.g. `"md"` or `"rst"`.
    pub extension: String,
    /// The name of the parser plugin to use (its `name` in the project
    /// config); it must parse `extension`. Omitted: the first parser in
    /// config order that takes `extension`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parser: Option<String>,
    /// The source path to give the parsed document (and its diagnostics),
    /// usually the document the text will be part of.
    pub source: String,
    /// The text.
    pub text: String,
    /// Present to parse a piece of a document; see [`Fragment`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fragment: Option<Fragment>,
    /// Where `text` really comes from; see [`Origin`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

/// Result of [`request::Parse`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ParseResult {
    /// The parsed document.
    pub document: Document,
    /// Problems found while parsing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Files the result depends on besides the request, such as included
    /// files: absolute paths, or paths relative to the project directory
    /// (`project.root`), with `/` separators. A cached result is only reused
    /// while they are unchanged (a file that did not exist must still not
    /// exist), and `lsdocs serve` rebuilds when they change. List files
    /// looked for but missing too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

/// Not on the wire since 1.0-rc.2; kept for the SDK's legacy traits.
/// Parameters of `ParseTransformEach`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ParseTransformEachParams {
    /// The document to collect from.
    pub document: Document,
}

/// Not on the wire since 1.0-rc.2; kept for the SDK's legacy traits.
/// Result of `ParseTransformEach`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ParseTransformEachResult {
    /// Data gathered from the document, in any shape the plugin likes.
    #[serde(default)]
    pub data: Value,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Files the result depends on besides the request, such as included
    /// files: absolute paths, or paths relative to the project directory
    /// (`project.root`), with `/` separators. A cached result is only reused
    /// while they are unchanged (a file that did not exist must still not
    /// exist), and `lsdocs serve` rebuilds when they change. List files
    /// looked for but missing too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

/// Not on the wire since 1.0-rc.2; kept for the SDK's legacy traits.
/// Parameters of `ParseTransformAll`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ParseTransformAllParams {
    /// What this plugin collected from every document: a map from each
    /// document's `source` to its collected `data`.
    #[serde(default)]
    pub collected: Value,
}

/// Not on the wire since 1.0-rc.2; kept for the SDK's legacy traits.
/// Result of `ParseTransformAll`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ParseTransformAllResult {
    /// Documents the plugin generates, with no source file: each one's
    /// `source` is a path no source file has (it names the output, as a
    /// source path would). The host normalizes them, and they go through
    /// this plugin's apply pass, the transformers after it and rendering
    /// like any other document.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<Document>,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Files the result depends on besides the request, such as included
    /// files: absolute paths, or paths relative to the project directory
    /// (`project.root`), with `/` separators. A cached result is only reused
    /// while they are unchanged (a file that did not exist must still not
    /// exist), and `lsdocs serve` rebuilds when they change. List files
    /// looked for but missing too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

/// Not on the wire since 1.0-rc.2; kept for the SDK's legacy traits.
/// Parameters of `RenderTransformEach`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderTransformEachParams {
    /// The document to transform.
    pub document: Document,
    /// What this plugin collected from every document: a map from each
    /// document's `source` to its collected `data`. Null if the plugin does
    /// not collect. Over the wire the host leaves it null and sends it once
    /// beforehand with `ParseTransformAll`; the plugin SDK fills
    /// it back in, so handlers always see it here.
    #[serde(default)]
    pub collected: Value,
}

/// Not on the wire since 1.0-rc.2; kept for the SDK's legacy traits.
/// Result of `RenderTransformEach`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderTransformEachResult {
    /// The transformed document.
    pub document: Document,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Files the result depends on besides the request, such as included
    /// files: absolute paths, or paths relative to the project directory
    /// (`project.root`), with `/` separators. A cached result is only reused
    /// while they are unchanged (a file that did not exist must still not
    /// exist), and `lsdocs serve` rebuilds when they change. List files
    /// looked for but missing too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

/// Parameters of [`request::Render`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderParams {
    /// The document to render.
    pub document: Document,
    /// Output format, one of the plugin's [`RenderCapability::formats`].
    pub format: String,
}

/// Result of [`request::Render`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderResult {
    /// The rendered output. Sent as MessagePack `bin`.
    #[serde(with = "serde_bytes")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<u8>"))]
    pub output: Vec<u8>,
    /// File extension for the output, without the dot, e.g. `"html"`.
    pub extension: String,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Data about the page, in any shape the plugin likes, carried in
    /// [`RenderedPage::data`] in the `pages` export that `assemble` hooks
    /// read (a search index's entry for the page, say). Cached with the
    /// result, so a page that is not rendered again keeps it. Omitted
    /// when null.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

/// Not on the wire since 1.0-rc.2; kept for the SDK's legacy traits.
/// Parameters of `RenderTransformAll`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderTransformAllParams {
    /// Output format the pages were rendered to.
    pub format: String,
    /// Every page rendered, sorted by source path.
    #[serde(default)]
    pub pages: Vec<RenderedPage>,
}

/// A page written by the render phase.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderedPage {
    /// The document's source path.
    pub source: String,
    /// Where the page was written, relative to the output directory, with
    /// `/` separators, e.g. `guide/intro.html`.
    pub path: String,
    /// The document's metadata after the hooks ran.
    #[serde(default, skip_serializing_if = "Metadata::is_empty")]
    pub metadata: Metadata,
    /// The `data` of the page's [`RenderResult`]. Omitted when null.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

/// Not on the wire since 1.0-rc.2; kept for the SDK's legacy traits.
/// Result of `RenderTransformAll`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderTransformAllResult {
    /// Extra files to write.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<OutputFile>,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// Parameters of [`request::HookDocument`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookDocumentParams {
    /// The id of the hook to run, as declared in [`Capabilities::hooks`].
    pub hook: String,
    /// The document to run it on.
    pub document: Document,
}

/// Result of [`request::HookDocument`]. Every field is optional.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookDocumentResult {
    /// The document, if the hook changed its tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<Document>,
    /// Metadata to merge into the document's; a `null` value removes the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Metadata>,
    /// Values to export by name.
    #[serde(default, skip_serializing_if = "Metadata::is_empty")]
    pub exports: Metadata,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Files the result depends on, as in [`ParseResult::dependencies`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

/// Parameters of [`request::HookProject`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookProjectParams {
    /// The id of the hook to run, as declared in [`Capabilities::hooks`].
    pub hook: String,
}

/// Result of [`request::HookProject`]. Every field is optional.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookProjectResult {
    /// Values to export by name.
    #[serde(default, skip_serializing_if = "Metadata::is_empty")]
    pub exports: Metadata,
    /// Documents the hook generates, which join the project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<Document>,
    /// Files for the host to write.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<OutputFile>,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Files the result depends on, as in [`ParseResult::dependencies`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

/// Parameters of [`request::Export`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExportParams {
    /// The export's name.
    pub name: String,
    /// The exported value.
    pub value: Value,
}

/// A file for the host to write.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OutputFile {
    /// Path relative to the output directory, with `/` separators. It may
    /// not leave the output directory or replace a rendered page.
    pub path: String,
    /// The file's content. Sent as MessagePack `bin`.
    #[serde(with = "serde_bytes")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<u8>"))]
    pub output: Vec<u8>,
}

// ---------------------------------------------------------------------------
// Diagnostics and notifications
// ---------------------------------------------------------------------------

/// A problem to report to the user, modeled on LSP diagnostics.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Diagnostic {
    /// How serious the problem is.
    pub severity: Severity,
    /// What is wrong.
    pub message: String,
    /// Source file the problem is in, relative to the source directory, or
    /// absolute for a file outside it (see [`Origin`]); `/` separators.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Where in `source` the problem is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    /// A short identifier for the kind of problem, e.g. `"broken-link"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

/// Severity of a [`Diagnostic`].
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The build fails.
    #[default]
    Error,
    /// Probably a mistake, but the build continues.
    Warning,
    /// Worth knowing.
    Info,
    /// A suggestion.
    Hint,
}

/// Parameters of [`notification::Cancel`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CancelParams {
    /// Id of the request to cancel.
    pub id: u32,
}

/// Parameters of [`notification::Log`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LogParams {
    /// Log level.
    pub level: LogLevel,
    /// The message.
    pub message: String,
}

/// Level of a [`LogParams`] message.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// Errors.
    Error,
    /// Warnings.
    Warn,
    /// General information.
    #[default]
    Info,
    /// Debugging detail.
    Debug,
    /// Very verbose detail.
    Trace,
}

/// Parameters of [`notification::Progress`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ProgressParams {
    /// What is being worked on.
    pub message: String,
    /// Percent complete, 0-100, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percentage: Option<u8>,
}

/// Parameters of [`notification::Diagnostics`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DiagnosticsParams {
    /// The diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

// ---------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------

/// MessagePack encoding following the protocol's rules.
pub mod msgpack {
    use serde::{Serialize, de::DeserializeOwned};

    pub use rmp_serde::decode::Error as DecodeError;
    pub use rmp_serde::encode::Error as EncodeError;

    /// Encodes a value. Structs become maps keyed by field name, never
    /// positional arrays.
    pub fn encode<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, EncodeError> {
        rmp_serde::to_vec_named(value)
    }

    /// Decodes a value.
    pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, DecodeError> {
        rmp_serde::from_slice(bytes)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    #[test]
    fn role_patterns_cover_a_domain() {
        let syntax = Syntax {
            roles: vec![
                RoleSyntax { name: "kbd".into() },
                RoleSyntax {
                    name: "py:*".into(),
                },
                RoleSyntax {
                    name: "py:func".into(),
                },
            ],
            ..Syntax::default()
        };
        assert!(syntax.has_role("kbd"));
        assert!(syntax.has_role("py:func"));
        assert!(syntax.has_role("py:meth"));
        // A name declared exactly wins over a pattern.
        assert_eq!(
            syntax.role("py:func").map(|r| r.name.as_str()),
            Some("py:func")
        );
        assert_eq!(
            syntax.role("py:meth").map(|r| r.name.as_str()),
            Some("py:*")
        );
        // A pattern covers one domain, and roles with one.
        assert!(!syntax.has_role("py"));
        assert!(!syntax.has_role("py:"));
        assert!(!syntax.has_role("cpp:func"));
        assert!(!syntax.has_role("func"));
        assert!(!RoleSyntax { name: "*".into() }.matches("kbd"));
    }

    #[test]
    fn versions_are_compatible_within_a_major_version() {
        use super::compatible;
        assert!(compatible("1.0", "1.3"));
        assert!(!compatible("1.0", "2.0"));
        assert!(compatible("1.0-rc.0", "1.0-rc.0"));
        assert!(!compatible("1.0-rc.0", "1.0-rc.1"));
        assert!(!compatible("1.0-rc.0", "1.0"));
        assert!(!compatible("", ""));
    }

    use super::*;
    use lsdocs_doctree::{Heading, text};
    use std::fmt::Debug;

    fn round_trip<T>(value: &T) -> Vec<u8>
    where
        T: Serialize + DeserializeOwned + PartialEq + Debug,
    {
        let bytes = msgpack::encode(value).unwrap();
        assert_eq!(&msgpack::decode::<T>(&bytes).unwrap(), value);
        bytes
    }

    /// Whether `bytes` starts with a MessagePack map header.
    fn is_map(bytes: &[u8]) -> bool {
        matches!(bytes[0], 0x80..=0x8f | 0xde | 0xdf)
    }

    #[test]
    fn structs_encode_as_maps() {
        let bytes = round_trip(&ProgramInfo {
            name: "lsdocs".into(),
            version: "0.1.0".into(),
        });
        assert!(is_map(&bytes), "{bytes:x?}");
    }

    #[test]
    fn unit_enums_encode_as_strings() {
        let bytes = round_trip(&Severity::Warning);
        assert_eq!(bytes, b"\xa7warning");
    }

    #[test]
    fn render_output_is_binary() {
        let bytes = round_trip(&RenderResult {
            output: b"<p>hi</p>".to_vec(),
            extension: "html".into(),
            ..RenderResult::default()
        });
        // `bin 8` header followed by the length, then the raw bytes.
        let needle = b"\xc4\x09<p>hi</p>";
        assert!(
            bytes.windows(needle.len()).any(|w| w == needle),
            "{bytes:x?}"
        );
    }

    #[test]
    fn documents_round_trip_through_msgpack() {
        let mut document = Document::new("index.md");
        document.children.push(
            Heading {
                level: 2,
                children: vec![text("Hello")],
                ..Heading::default()
            }
            .into(),
        );
        round_trip(&RenderTransformEachParams {
            document,
            collected: serde_json::json!({"index.md": ["Hello"]}),
        });
    }

    #[test]
    fn hook_methods() {
        assert_eq!(<request::HookDocument as Request>::METHOD, "hook/document");
        assert_eq!(<request::HookProject as Request>::METHOD, "hook/project");
        assert_eq!(<request::Export as Request>::METHOD, "export");
    }

    #[test]
    fn empty_hook_document_result_is_an_empty_map() {
        assert_eq!(
            serde_json::to_value(HookDocumentResult::default()).unwrap(),
            serde_json::json!({})
        );
    }

    #[test]
    fn version_is_rc2() {
        assert_eq!(PROTOCOL_VERSION, "1.0-rc.2");
    }

    #[test]
    fn capabilities_serialization() {
        assert_eq!(
            serde_json::to_value(Capabilities::default()).unwrap(),
            serde_json::json!({})
        );
        let capabilities = Capabilities {
            hooks: vec![HookDecl {
                id: "toc".into(),
                scope: Scope::Document,
                stage: Stage::Decorate,
                reads: Some(vec![Data::Node("heading".into())]),
                writes: None,
                before: vec![],
                after: vec!["x".into()],
            }],
            defines: Defines {
                nodes: vec![NodeDefinition {
                    name: "custom:box".into(),
                    is_override: false,
                }],
                directives: vec![Definition {
                    syntax: DirectiveSyntax::default(),
                    is_override: true,
                }],
                roles: vec![Definition {
                    syntax: RoleSyntax {
                        name: "py:*".into(),
                    },
                    is_override: false,
                }],
            },
            ..Capabilities::default()
        };
        let json = serde_json::to_value(&capabilities).unwrap();
        assert_eq!(json["defines"]["directives"][0]["override"], true);
        let back: Capabilities = serde_json::from_value(json).unwrap();
        assert_eq!(back, capabilities);
    }

    #[test]
    fn method_names() {
        assert_eq!(request::HostParse::METHOD, "host/parse");
        assert_eq!(notification::Cancel::METHOD, "$/cancel");
    }

    #[test]
    fn fragment_fields_are_optional() {
        let params: HostParseParams = serde_json::from_value(serde_json::json!({
            "extension": "md", "source": "a.md", "text": "x"
        }))
        .unwrap();
        assert_eq!(params.parser, None);
        assert_eq!(params.fragment, None);
        assert_eq!(params.origin, None);

        let fragment: Fragment = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(fragment.context, FragmentContext::Block);
        let origin: Origin =
            serde_json::from_value(serde_json::json!({"source": "/a.rs"})).unwrap();
        assert_eq!(origin.offset, 0);
        assert_eq!(
            serde_json::to_value(&origin).unwrap(),
            serde_json::json!({"source": "/a.rs"})
        );
        let inline = Fragment {
            context: FragmentContext::Inline,
        };
        assert_eq!(
            serde_json::to_value(inline).unwrap(),
            serde_json::json!({"context": "inline"})
        );
    }

    #[test]
    fn data_items_are_one_key_maps() {
        let items = vec![
            Data::Node("section".into()),
            Data::Metadata("toc".into()),
            Data::Export("py-objects".into()),
            Data::Documents(Empty {}),
            Data::Any(Empty {}),
        ];
        assert_eq!(
            serde_json::to_value(&items).unwrap(),
            serde_json::json!([
                {"node": "section"}, {"metadata": "toc"}, {"export": "py-objects"},
                {"documents": {}}, {"any": {}}
            ])
        );
    }

    #[test]
    fn hook_decl_defaults_to_any() {
        let h: HookDecl = serde_json::from_value(serde_json::json!(
            {"id": "x", "scope": "document", "stage": "resolve"}))
        .unwrap();
        assert_eq!(h.reads(), vec![Data::Any(Empty {})]);
        assert_eq!(h.writes(), vec![Data::Any(Empty {})]);
        assert!(h.node_filter().is_empty());
    }

    #[test]
    fn node_filter_lists_node_reads() {
        let h = HookDecl {
            id: "x".into(),
            scope: Scope::Document,
            stage: Stage::Structure,
            reads: Some(vec![
                Data::Node("heading".into()),
                Data::Metadata("m".into()),
            ]),
            writes: None,
            before: vec![],
            after: vec![],
        };
        assert_eq!(h.node_filter(), vec!["heading"]);
    }

    #[test]
    fn unknown_scope_is_a_decode_error() {
        let r: Result<HookDecl, _> = serde_json::from_value(serde_json::json!(
            {"id": "x", "scope": "workspace", "stage": "resolve"}));
        assert!(r.is_err());
    }

    #[test]
    fn stages_are_ordered() {
        assert!(
            Stage::Structure < Stage::Resolve
                && Stage::Resolve < Stage::Decorate
                && Stage::Decorate < Stage::Assemble
        );
    }

    #[test]
    fn override_is_spelled_override_on_the_wire() {
        let d = NodeDefinition {
            name: "custom:admonition".into(),
            is_override: true,
        };
        assert_eq!(
            serde_json::to_value(&d).unwrap(),
            serde_json::json!({"name": "custom:admonition", "override": true})
        );
    }

    #[test]
    fn definition_override_is_flattened() {
        let mut d = Definition {
            syntax: RoleSyntax {
                name: "py:*".into(),
            },
            is_override: true,
        };
        assert_eq!(
            serde_json::to_value(&d).unwrap(),
            serde_json::json!({"name": "py:*", "override": true})
        );
        d.is_override = false;
        assert_eq!(
            serde_json::to_value(&d).unwrap(),
            serde_json::json!({"name": "py:*"})
        );
        let back: Definition<RoleSyntax> =
            serde_json::from_value(serde_json::json!({"name": "py:*", "override": true})).unwrap();
        assert!(back.is_override);
    }

    #[test]
    fn export_names() {
        assert!(Data::is_valid_export_name("toc.collected"));
        assert!(Data::is_valid_export_name("py-objects_2"));
        assert!(!Data::is_valid_export_name(""));
        assert!(!Data::is_valid_export_name("a b"));
        assert!(!Data::is_valid_export_name("caf\u{e9}"));
    }
}
