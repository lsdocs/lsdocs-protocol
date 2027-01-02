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
//!    [`request::Collection`] handing over the collections a hook reads),
//!    then [`request::Render`].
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

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub use lsdocs_doctree as doctree;

pub mod shape;
use lsdocs_doctree::{Document, Metadata, Node, Span, Value};
pub use shape::{CompoundShape, Field, NamedShape, Shape};

/// Protocol version spoken by this crate, a semver `MAJOR.MINOR.PATCH`.
/// See [`compatible`] and "Versions" in `spec/wire.md`.
pub const PROTOCOL_VERSION: &str = "0.11.1";

/// Whether peers speaking protocol versions `a` and `b` can talk, by the
/// caret rule: the same minor version before 1.0 (`0.9.0` and `0.9.3`),
/// the same major version after. Patch versions only add things older
/// peers can ignore. A version that is not `MAJOR.MINOR.PATCH` is
/// compatible with nothing.
pub fn compatible(a: &str, b: &str) -> bool {
    fn parse(v: &str) -> Option<(u64, u64)> {
        let mut parts = v.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let _patch: u64 = parts.next()?.parse().ok()?;
        parts.next().is_none().then_some((major, minor))
    }
    match (parse(a), parse(b)) {
        (Some((0, a_minor)), Some((0, b_minor))) => a_minor == b_minor,
        (Some((a_major, _)), Some((b_major, _))) => a_major != 0 && a_major == b_major,
        _ => false,
    }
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
        /// Host -> plugin. Hands a plugin a complete collection of a
        /// format, once, before its first hook or render that reads it.
        Collection = "collection", CollectionParams => ();
        /// Host -> plugin. Renders one document to an output format.
        Render = "render", RenderParams => RenderResult;
        /// Plugin -> host. Parses a piece of text with the parser that
        /// takes files of an extension, e.g. a doc comment written in
        /// Markdown, while the plugin works on a request. The result is not
        /// normalized.
        HostParse = "host/parse", HostParseParams => ParseResult;
        /// Host -> plugin. Draws nodes of the kinds the plugin said it
        /// draws ([`NodeDefinition::draws`]), for a renderer that asked
        /// with [`HostRender`].
        Draw = "draw", DrawParams => DrawResult;
        /// Plugin -> host. What a renderer puts in place of nodes other
        /// plugins draw ([`InitializedParams::drawn`]), while it renders a
        /// document.
        HostRender = "host/render", HostRenderParams => DrawResult;
        /// Host -> plugin. Runs one of the commands the plugin declared in
        /// [`Capabilities::commands`], in a session of its own over the
        /// `pipe` transport, so the plugin may use its stdin and stdout.
        Command = "command", CommandParams => CommandResult;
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
        Initialized = "initialized", InitializedParams;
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
    /// Absolute path of the output directory: the site root, without any
    /// plugin's output prefix. Lets a plugin read what earlier builds left
    /// there (a list of versions, say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_dir: Option<String>,
    /// A version request from the command line (`lsdocs build version`),
    /// for whichever plugin builds versions; absent otherwise. The
    /// version itself is [`ProjectInfo::version`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versioning: Option<VersionRequest>,
    /// Every file under the source directory (documents and static assets
    /// alike), relative to it with `/` separators, sorted. Lets transformers
    /// check links to files that are not documents, such as images.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// What the command line asked of a versioned build, besides the version:
/// each field is present only when given there, and replaces the
/// versioning plugin's own setting.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct VersionRequest {
    /// Names that point at this version, e.g. `["latest"]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    /// Whether the site root leads to this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<bool>,
    /// The version's label for readers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// What the rendered site is, e.g. for building links.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Protocol version the host speaks, e.g. `"0.9.0"`.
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
    /// Absolute path of the plugin's stash: a directory of its own for
    /// files it makes during the build, kept between builds. A `file`
    /// value naming `{"stash": "<path>"}` is relative to the writer's
    /// stash.
    #[serde(default)]
    pub stash: String,
}

/// Parameters of [`notification::Initialized`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InitializedParams {
    /// Collections the plugin writes that no configured plugin reads, in
    /// any format; the host drops their entries, so the plugin may skip the
    /// work.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<String>,
    /// The site as the build writes it, when a plugin declared an output
    /// prefix: `base_url` ends in the whole prefix and `/`. Plugins use
    /// it instead of the `initialize` one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<SiteInfo>,
    /// The whole output prefix (every declared prefix, joined in config
    /// order), when a plugin declared one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_prefix: Option<String>,
    /// For a renderer: by markup, the node kinds that plugins draw in it
    /// (see [`request::HostRender`]).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub drawn: BTreeMap<String, Vec<String>>,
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
    /// A folder (an output path) the whole build is written under, e.g.
    /// a version. Prefixes of several plugins are joined in config order,
    /// the first outermost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_prefix: Option<String>,
    /// Node kinds, directives and roles the plugin defines. The host
    /// passes the resolved directives and roles to parsers
    /// ([`ParseParams::syntax`]), which turn them into `custom` nodes.
    #[serde(default, skip_serializing_if = "Defines::is_empty")]
    pub defines: Defines,
    /// The command-line tools the plugin offers, run with
    /// [`request::Command`] (`lsdocs <name> [args...]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<CommandSpec>,
}

/// A command-line tool a plugin offers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CommandSpec {
    /// The command's name, as typed after `lsdocs`; see
    /// [`valid_command_name`].
    pub name: String,
    /// What it does, in one line of plain text.
    pub summary: String,
    /// Whether the command is about the plugin's own part of a project, so
    /// that it makes sense to run it for each of several plugins that offer
    /// it. If all of them say so, the host does. Else a name that more than
    /// one plugin offers is an error.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub each: bool,
}

/// Whether `name` can name a command: `[a-z][a-z0-9-]*`.
pub fn valid_command_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Params of [`request::Command`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CommandParams {
    /// The command, one of the plugin's [`Capabilities::commands`].
    pub name: String,
    /// The arguments given after the command's name, untouched.
    #[serde(default)]
    pub args: Vec<String>,
    /// The user's working directory, absolute. The plugin's own working
    /// directory is still the project directory.
    pub cwd: String,
}

/// Result of [`request::Command`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CommandResult {
    /// The command's exit code.
    pub exit_code: i32,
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
    pub options: std::collections::BTreeMap<String, OptionSpec>,
    /// What its content is.
    #[serde(default, skip_serializing_if = "ContentSyntax::is_none")]
    pub content: ContentSyntax,
    /// What it does, in Markdown, for completion menus and hover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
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

/// A directive option: what it takes and, optionally, what it does. On
/// the wire it is the bare kind (`"flag"`) without a description, or
/// `{"kind": "flag", "description": "..."}`; both forms are read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OptionSpec {
    /// What the option takes.
    pub kind: OptionSyntax,
    /// What it does, in Markdown, for completion menus and hover.
    pub description: Option<String>,
}

impl From<OptionSyntax> for OptionSpec {
    fn from(kind: OptionSyntax) -> Self {
        Self {
            kind,
            description: None,
        }
    }
}

/// The two wire forms of an [`OptionSpec`].
#[derive(Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
enum OptionSpecWire {
    /// The bare kind.
    Kind(OptionSyntax),
    /// The kind with a description.
    Described {
        /// What the option takes.
        kind: OptionSyntax,
        /// What it does.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
}

impl Serialize for OptionSpec {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match &self.description {
            None => OptionSpecWire::Kind(self.kind),
            Some(d) => OptionSpecWire::Described {
                kind: self.kind,
                description: Some(d.clone()),
            },
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for OptionSpec {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match OptionSpecWire::deserialize(d)? {
            OptionSpecWire::Kind(kind) => kind.into(),
            OptionSpecWire::Described { kind, description } => Self { kind, description },
        })
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for OptionSpec {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "OptionSpec".into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        OptionSpecWire::json_schema(generator)
    }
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
    /// What it does, in Markdown, for completion menus and hover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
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
    /// Nodes of a kind (e.g. `"heading"` or `"custom:mermaid"`); `"*"`
    /// for every known document-tree node, directives and roles
    /// included.
    Node(String),
    /// Directive nodes of a name, e.g. `"note"`.
    Directive(String),
    /// Role nodes of a name, e.g. `"py:func"`, or every role of a domain,
    /// e.g. `"py:*"`.
    Role(String),
    /// A document metadata key.
    Metadata(String),
    /// A collection, with the shape the hook reads or writes.
    Collection(CollectionItem),
    /// The set of documents itself.
    Documents(Empty),
    /// The format the build is for (reads only): a hook that does not
    /// declare it may be given a result made for another format.
    Format(Empty),
}

/// A collection a hook reads or writes: `{"name": ..., "shape": ...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CollectionItem {
    /// The collection's name, global to the project.
    pub name: String,
    /// For a reader, what it requires of each entry; for a writer, what
    /// it provides.
    pub shape: Shape,
}

impl Data {
    /// Whether `name` is a valid collection name: non-empty, ASCII
    /// letters, digits, `-`, `_` and `.`.
    pub fn is_valid_collection_name(name: &str) -> bool {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    }

    /// The node kinds this item selects, as a pattern for
    /// [`kind_matches`]: a node item's kind, `"directive:<name>"` or
    /// `"role:<name>"`; `None` for other items.
    pub fn kind_pattern(&self) -> Option<String> {
        match self {
            Data::Node(kind) => Some(kind.clone()),
            Data::Directive(name) => Some(format!("directive:{name}")),
            Data::Role(name) => Some(format!("role:{name}")),
            _ => None,
        }
    }
}

/// Whether a node kind (see `Node::kind`) matches a pattern: `"*"`
/// matches every kind, `"role:<domain>:*"` every role of that domain, and
/// anything else only itself.
pub fn kind_matches(pattern: &str, kind: &str) -> bool {
    if pattern == "*" || pattern == kind {
        return true;
    }
    match pattern
        .strip_prefix("role:")
        .and_then(|p| p.strip_suffix(":*"))
    {
        Some(domain) if !domain.is_empty() => kind
            .strip_prefix("role:")
            .and_then(|k| k.strip_prefix(domain))
            .and_then(|k| k.strip_prefix(':'))
            .is_some_and(|role| !role.is_empty()),
        _ => false,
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
    /// Bring pages into being: from settings, environment conditions,
    /// files, or the source pages. Every later stage sees every page
    /// generated here.
    Generate,
    /// Bring in content: expand placeholders, sections, toctrees,
    /// numbering.
    Draft,
    /// Check references and turn them into links; collect and use
    /// inventories.
    Edit,
    /// Presentation on the final tree: toc, nav, highlighting.
    Layout,
    /// After render: project files that point into every rendered page
    /// (a sitemap, a search index).
    Index,
    /// After `index`: checks on what goes out (warnings, stats, a report).
    Audit,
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
    /// Its order within its stage, from 0 to [`MAX_PRIORITY`]: lower runs
    /// first. Defaults to [`DEFAULT_PRIORITY`].
    #[serde(
        default = "default_priority",
        skip_serializing_if = "is_default_priority"
    )]
    pub priority: u16,
    /// The formats it runs for, by name; empty for all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formats: Vec<String>,
    /// What it reads.
    pub reads: Vec<Data>,
    /// What it writes.
    pub writes: Vec<Data>,
}

/// A hook's priority when it declares none.
pub const DEFAULT_PRIORITY: u16 = 500;

/// The highest priority a hook may declare.
pub const MAX_PRIORITY: u16 = 999;

fn default_priority() -> u16 {
    DEFAULT_PRIORITY
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference
fn is_default_priority(p: &u16) -> bool {
    *p == DEFAULT_PRIORITY
}

impl HookDecl {
    /// Whether the hook runs in a build of `format`.
    pub fn runs_for(&self, format: &str) -> bool {
        self.formats.is_empty() || self.formats.iter().any(|f| f == format)
    }

    /// Whether the hook's result may depend on the format.
    pub fn reads_format(&self) -> bool {
        self.reads.iter().any(|d| matches!(d, Data::Format(_)))
    }

    /// The node kind patterns the hook reads (see [`kind_matches`]),
    /// except `"*"`, which does not narrow the documents it is run on.
    pub fn node_filter(&self) -> Vec<String> {
        self.reads
            .iter()
            .filter_map(Data::kind_pattern)
            .filter(|p| p != "*")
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
    /// The markups the plugin draws the node in, e.g. `["html", "latex"]`
    /// (see [`request::Draw`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draws: Vec<String>,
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
    /// The directives and roles the parser's format builds in. They are
    /// the base that plugin definitions apply over.
    #[serde(default, skip_serializing_if = "Builtins::is_empty")]
    pub builtins: Builtins,
}

/// The directives and roles a parser's format builds in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Builtins {
    /// Built-in directives.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub directives: Vec<DirectiveSyntax>,
    /// Built-in roles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<RoleSyntax>,
}

impl Builtins {
    /// Whether nothing is built in.
    pub fn is_empty(&self) -> bool {
        self.directives.is_empty() && self.roles.is_empty()
    }
}

/// An output format, as a request names the one it is for.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FormatInfo {
    /// Its name, e.g. `"pdf"`.
    pub name: String,
    /// What its text is written in, e.g. `"typst"`.
    pub markup: String,
}

/// HTML, the format of a build that names none.
impl Default for FormatInfo {
    fn default() -> Self {
        RenderFormat::from("html").info()
    }
}

/// A format a plugin renders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderFormat {
    /// Its name, as `lsdocs build --format` takes it, e.g. `"pdf"`:
    /// lowercase letters, digits and `-`, starting with a letter (see
    /// [`is_valid_name`](Self::is_valid_name)).
    pub name: String,
    /// What its text is written in, e.g. `"typst"`: the `format` of the
    /// `raw` nodes it shows, and what plugins draw nodes in. Omitted: its
    /// name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub markup: Option<String>,
    /// Whether its files go to a directory of their own, beside the output
    /// directory, and not in it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub separate: bool,
    /// Whether each document becomes a file, as is the default. If not
    /// (a book), only the entries of a [`RenderResult`] are used.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub pages: bool,
}

impl RenderFormat {
    /// Whether `name` may be a format's name: `[a-z][a-z0-9-]*`. It becomes
    /// part of a directory's name and an item of a list with commas.
    pub fn is_valid_name(name: &str) -> bool {
        name.starts_with(|c: char| c.is_ascii_lowercase())
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    }

    /// The format as requests name it.
    pub fn info(&self) -> FormatInfo {
        FormatInfo {
            name: self.name.clone(),
            markup: self.markup.clone().unwrap_or_else(|| self.name.clone()),
        }
    }
}

/// The format `name`, with a file for each document.
impl From<&str> for RenderFormat {
    fn from(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            markup: None,
            separate: false,
            pages: true,
        }
    }
}

fn yes() -> bool {
    true
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde passes a reference
fn is_true(value: &bool) -> bool {
    *value
}

/// Rendering capability.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderCapability {
    /// The output formats produced.
    pub formats: Vec<RenderFormat>,
    /// Collections the renderer reads, complete before it renders
    /// (collection items only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reads: Vec<Data>,
    /// Collections the renderer writes entries to (collection items
    /// only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub writes: Vec<Data>,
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
/// the document's metadata and `sources` are not read, so their spans have
/// no [`Span::source`]. The host does not normalize a fragment's ids or
/// link targets: that happens on the document it ends up in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Fragment {
    /// What kind of nodes to return.
    #[serde(default)]
    pub context: FragmentContext,
    /// The preset of the parser's rules the text is written for, by a name
    /// the sender and the parser agree on, e.g. `"doxygen"`: the parser
    /// adds the preset's rules to its own. A parser without a preset of
    /// that name ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialect_preset: Option<String>,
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
    /// For text not contiguous in `source` (a doc comment without its
    /// markers and indentation, with placeholders for the constructs its
    /// extractor took out): pairs of a span of the text and the span of
    /// `source` it comes from, sorted by `text.start` and not overlapping.
    /// `offset` is then unused. An offset inside a pair's `text` maps by
    /// its distance from `text.start` where the two spans have the same
    /// length, else to `source.start` (a placeholder standing for a
    /// longer construct); a span's end at `text.end` maps to `source.end`.
    /// An offset in no pair is unmapped. Empty: the text is contiguous at
    /// `offset`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spans: Vec<OriginSpan>,
}

/// One run of fragment text and where it comes from (see
/// [`Origin::spans`]). Neither span has a [`Span::source`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OriginSpan {
    /// Byte offsets in the fragment text.
    pub text: Span,
    /// Byte offsets in [`Origin::source`].
    pub source: Span,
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
    /// looked for but missing too. A directory stands for the list of what
    /// is directly in it: it changes when an entry is added or removed, not
    /// when the content of a file in it does.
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
    pub format: FormatInfo,
}

/// Result of [`request::Render`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RenderResult {
    /// The rendered output. Sent as MessagePack `bin`. Not used for a
    /// format without [`RenderFormat::pages`], as `extension`: both may be
    /// omitted then.
    #[serde(default, with = "serde_bytes")]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<u8>"))]
    pub output: Vec<u8>,
    /// File extension for the output, without the dot, e.g. `"html"`.
    #[serde(default)]
    pub extension: String,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Entries for the collections the renderer writes
    /// ([`RenderCapability::writes`]), e.g. a search index's record for
    /// the page. Cached with the result, so a page that is not rendered
    /// again keeps them.
    #[serde(
        default,
        skip_serializing_if = "Entries::is_empty",
        deserialize_with = "entries::deserialize"
    )]
    pub entries: Entries,
    /// Files and directories the result depends on, as in
    /// [`ParseResult::dependencies`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

/// Parameters of [`request::Draw`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DrawParams {
    /// The format to draw for.
    pub format: FormatInfo,
    /// The path of the document the nodes are in, as its `source`.
    pub source: String,
    /// The nodes to draw, in document order.
    pub nodes: Vec<Node>,
}

/// Parameters of [`request::HostRender`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HostRenderParams {
    /// The format being rendered.
    pub format: FormatInfo,
    /// The path of the document the nodes are in, as its `source`.
    pub source: String,
    /// The outermost nodes of the document that plugins draw, in document
    /// order.
    pub nodes: Vec<Node>,
    /// The kinds the renderer draws itself, e.g. `"custom:button"`: they
    /// are left as they are within `nodes` and what stands for them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<String>,
}

/// Result of [`request::Draw`] and [`request::HostRender`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DrawResult {
    /// For each node of the request, in order, what stands for it: `raw`
    /// nodes in the format's markup, and around or between them nodes for
    /// the renderer to draw, usually the node's children. `None` if the
    /// plugin does not draw this one; the host then gives the renderer the
    /// node itself, with its children drawn.
    pub drawn: Vec<Option<Vec<Node>>>,
    /// Files that the nodes in `drawn` name, by the path they use. The
    /// renderer puts them where its format needs them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileEntry>,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Files and directories the result depends on, as in
    /// [`ParseResult::dependencies`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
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
}

/// Parameters of [`request::HookDocument`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookDocumentParams {
    /// The id of the hook to run, as declared in [`Capabilities::hooks`].
    pub hook: String,
    /// The document to run it on.
    pub document: Document,
    /// The format the build is for. What the hook returns may be used for
    /// other formats too unless it reads [`Data::Format`].
    pub format: FormatInfo,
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
    /// Entries for the collections the hook writes.
    #[serde(
        default,
        skip_serializing_if = "Entries::is_empty",
        deserialize_with = "entries::deserialize"
    )]
    pub entries: Entries,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Files and directories the result depends on, as in
    /// [`ParseResult::dependencies`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

/// Parameters of [`request::HookProject`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookProjectParams {
    /// The id of the hook to run, as declared in [`Capabilities::hooks`].
    pub hook: String,
    /// The format the build is for. What the hook returns may be used for
    /// other formats too unless it reads [`Data::Format`].
    pub format: FormatInfo,
}

/// Result of [`request::HookProject`]. Every field is optional.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct HookProjectResult {
    /// Entries for the collections the hook writes.
    #[serde(
        default,
        skip_serializing_if = "Entries::is_empty",
        deserialize_with = "entries::deserialize"
    )]
    pub entries: Entries,
    /// Documents the hook generates, which join the project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<Document>,
    /// Problems found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
    /// Files and directories the result depends on, as in
    /// [`ParseResult::dependencies`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

/// Entries a result adds, by collection name.
///
/// Values are JSON values; MessagePack `bin` in an entry (a `file`'s
/// bytes) decodes as a list of integers 0 to 255, which decodes back to
/// bytes in [`FileContent::Bytes`].
pub type Entries = std::collections::BTreeMap<String, Vec<Value>>;

/// Decoding [`Entries`] from MessagePack, which may hold `bin`.
mod entries {
    use std::fmt;

    use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};

    use super::{Entries, Value};

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Entries, D::Error> {
        let entries: std::collections::BTreeMap<String, Vec<AnyValue>> =
            serde::Deserialize::deserialize(d)?;
        Ok(entries
            .into_iter()
            .map(|(k, v)| (k, v.into_iter().map(|AnyValue(v)| v).collect()))
            .collect())
    }

    /// A JSON value that also accepts bytes.
    struct AnyValue(Value);

    impl<'de> serde::Deserialize<'de> for AnyValue {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            d.deserialize_any(AnyValueVisitor).map(AnyValue)
        }
    }

    struct AnyValueVisitor;

    impl<'de> Visitor<'de> for AnyValueVisitor {
        type Value = Value;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("any value")
        }
        fn visit_bool<E: de::Error>(self, v: bool) -> Result<Value, E> {
            Ok(Value::Bool(v))
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Value, E> {
            Ok(Value::from(v))
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Value, E> {
            Ok(Value::from(v))
        }
        fn visit_f64<E: de::Error>(self, v: f64) -> Result<Value, E> {
            Ok(serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number))
        }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Value, E> {
            Ok(Value::String(v.to_owned()))
        }
        fn visit_string<E: de::Error>(self, v: String) -> Result<Value, E> {
            Ok(Value::String(v))
        }
        fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Value, E> {
            Ok(Value::Array(v.iter().map(|b| Value::from(*b)).collect()))
        }
        fn visit_none<E: de::Error>(self) -> Result<Value, E> {
            Ok(Value::Null)
        }
        fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
            Ok(Value::Null)
        }
        fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
            d.deserialize_any(self)
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
            let mut items = Vec::new();
            while let Some(AnyValue(v)) = seq.next_element()? {
                items.push(v);
            }
            Ok(Value::Array(items))
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
            let mut out = serde_json::Map::new();
            while let Some((k, AnyValue(v))) = map.next_entry::<String, AnyValue>()? {
                out.insert(k, v);
            }
            Ok(Value::Object(out))
        }
    }
}

/// An entry of a collection as readers get it: the value, stamped by the
/// host with the plugin that wrote it and, for a document hook, the
/// document it was called on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Entry {
    /// The writing plugin's name.
    pub from: String,
    /// The document a document hook was called on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// The entry, reduced to the reader's shape.
    pub value: Value,
}

/// Parameters of [`request::Collection`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CollectionParams {
    /// The collection's name.
    pub name: String,
    /// Its entries, in graph order, then document source order, then
    /// result order.
    pub entries: Vec<Entry>,
    /// The format it belongs to: each has its own collections.
    pub format: FormatInfo,
}

/// The collection the host writes after render, one entry per page
/// ([`RenderedPage`]), read by `index` and `audit` hooks.
pub const PAGES: &str = "pages";

/// The collection the host reads and writes to the output at the end of
/// the build ([`FileEntry`]). `index` hooks may read the entries written
/// before render.
pub const FILES: &str = "files";

/// The shape of a [`PAGES`] entry: `{source, path, metadata}`.
pub fn pages_shape() -> Shape {
    record([
        ("source", NamedShape::Source.into()),
        ("path", NamedShape::OutputPath.into()),
        (
            "metadata",
            CompoundShape::Map(Box::new(NamedShape::Any.into())).into(),
        ),
    ])
}

/// The shape of a [`FILES`] entry: `{path, content, base?}`.
pub fn files_shape() -> Shape {
    let mut shape = record([
        ("path", NamedShape::OutputPath.into()),
        ("content", NamedShape::File.into()),
    ]);
    if let Shape::Compound(CompoundShape::Record(fields)) = &mut shape {
        fields.insert(
            "base".into(),
            Field::Optional {
                optional: CompoundShape::Enum(vec!["outside".into()]).into(),
            },
        );
    }
    shape
}

fn record<const N: usize>(fields: [(&str, Shape); N]) -> Shape {
    CompoundShape::Record(
        fields
            .into_iter()
            .map(|(k, v)| (k.to_owned(), Field::Required(v)))
            .collect(),
    )
    .into()
}

/// A file's content: a path in the writer's stash, or bytes (MessagePack
/// `bin`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FileContent {
    /// A path relative to the writing plugin's stash, `/`-separated.
    Stash(String),
    /// The bytes themselves.
    Bytes(
        #[serde(with = "serde_bytes")]
        #[cfg_attr(feature = "schema", schemars(with = "Vec<u8>"))]
        Vec<u8>,
    ),
}

/// An entry of the [`FILES`] collection: a file for the host to write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FileEntry {
    /// Path relative to the build's output folder (under any output
    /// prefix), or to the folder [`FileBase::Outside`] names, with `/`
    /// separators. It may not leave that folder or take a path a page or
    /// another file takes.
    pub path: String,
    /// The file's content.
    pub content: FileContent,
    /// Where `path` starts; omitted: under the whole output prefix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<FileBase>,
}

impl FileEntry {
    /// A file at `path` under the whole output prefix.
    pub fn new(path: impl Into<String>, content: FileContent) -> Self {
        Self {
            path: path.into(),
            content,
            base: None,
        }
    }

    /// A file at `path` in the folder the writing plugin's own output
    /// prefix sits in (next to its prefix folder).
    pub fn outside(path: impl Into<String>, content: FileContent) -> Self {
        Self {
            path: path.into(),
            content,
            base: Some(FileBase::Outside),
        }
    }
}

/// Where a [`FileEntry`]'s path starts, other than under the whole output
/// prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum FileBase {
    /// The folder the writing plugin's own prefix segment sits in. A
    /// plugin that declares no prefix may not use it.
    Outside,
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
    /// Where in `source` the problem is. In a result about a document, a
    /// node's span can be used as it is: if it has a [`Span::source`], the
    /// problem is in that file of the [`Document::sources`] of the result's
    /// document (if it has none, the request's), whatever `source` says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    /// A short identifier for the kind of problem, e.g. `"broken-link"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Ways to fix the problem, the preferred first; each edits the file
    /// the problem is in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixes: Vec<Fix>,
    /// A linter's finding rather than a problem with the build: hosts never
    /// count it as a build warning or error, whatever its severity.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lint: bool,
}

/// A way to fix a [`Diagnostic`]: edits applied together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Fix {
    /// What the fix does, e.g. `"remove the trailing whitespace"`.
    pub message: String,
    /// The edits, in the file the problem is in; they don't overlap.
    pub edits: Vec<TextEdit>,
    /// Whether the fix keeps the meaning, so tools may apply it without
    /// asking; omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub safe: bool,
}

/// A replacement of the text at `span` by `text`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TextEdit {
    /// The bytes replaced; without a [`Span::source`].
    pub span: Span,
    /// What replaces them.
    pub text: String,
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
    fn option_spec_wire_forms() {
        let short: OptionSpec = serde_json::from_str(r#""flag""#).unwrap();
        assert_eq!(
            short,
            OptionSpec {
                kind: OptionSyntax::Flag,
                description: None
            }
        );
        let long: OptionSpec =
            serde_json::from_str(r#"{"kind": "value", "description": "CSS class"}"#).unwrap();
        assert_eq!(long.description.as_deref(), Some("CSS class"));
        assert_eq!(serde_json::to_string(&short).unwrap(), r#""flag""#);
        assert_eq!(
            serde_json::to_value(&long).unwrap(),
            serde_json::json!({"kind": "value", "description": "CSS class"})
        );
    }

    #[test]
    fn descriptions_are_optional_on_the_wire() {
        let d: DirectiveSyntax = serde_json::from_str(r#"{"name": "note"}"#).unwrap();
        assert_eq!(d.description, None);
        assert!(!serde_json::to_string(&d).unwrap().contains("description"));
        let r: RoleSyntax =
            serde_json::from_str(r#"{"name": "kbd", "description": "A key."}"#).unwrap();
        assert_eq!(r.description.as_deref(), Some("A key."));
    }

    #[test]
    fn initialized_params_round_trip_site_and_prefix() {
        let params = InitializedParams {
            unread: vec![],
            site: Some(SiteInfo {
                title: None,
                base_url: Some("https://x.org/2.1/".into()),
            }),
            output_prefix: Some("2.1".into()),
            drawn: BTreeMap::new(),
        };
        let bytes = msgpack::encode(&params).unwrap();
        let back: InitializedParams = msgpack::decode(&bytes).unwrap();
        assert_eq!(back, params);
    }

    #[test]
    fn origin_spans_round_trip() {
        let mapped = Origin {
            source: "a.py".into(),
            offset: 0,
            spans: vec![OriginSpan {
                text: Span::new(0, 5),
                source: Span::new(10, 15),
            }],
        };
        let bytes = msgpack::encode(&mapped).unwrap();
        assert_eq!(msgpack::decode::<Origin>(&bytes).unwrap(), mapped);
        let shifted = Origin {
            source: "a.py".into(),
            offset: 3,
            spans: vec![],
        };
        assert_eq!(
            serde_json::to_value(&shifted).unwrap(),
            serde_json::json!({"source": "a.py", "offset": 3})
        );
    }

    #[test]
    fn fix_safe_round_trip() {
        let safe = Fix {
            message: "m".into(),
            edits: vec![],
            safe: true,
        };
        assert_eq!(serde_json::to_value(&safe).unwrap()["safe"], true);
        let bytes = msgpack::encode(&safe).unwrap();
        assert_eq!(msgpack::decode::<Fix>(&bytes).unwrap(), safe);
        let offered = Fix {
            message: "m".into(),
            ..Fix::default()
        };
        assert!(
            serde_json::to_value(&offered)
                .unwrap()
                .get("safe")
                .is_none()
        );
        let old: Fix =
            serde_json::from_value(serde_json::json!({"message": "m", "edits": []})).unwrap();
        assert!(!old.safe);
    }

    #[test]
    fn diagnostic_fixes_round_trip() {
        let lint = Diagnostic {
            severity: Severity::Info,
            message: "m".into(),
            code: Some("crlf".into()),
            lint: true,
            fixes: vec![Fix {
                message: "use LF".into(),
                edits: vec![TextEdit {
                    span: Span::new(1, 2),
                    text: String::new(),
                }],
                safe: false,
            }],
            ..Diagnostic::default()
        };
        let bytes = msgpack::encode(&lint).unwrap();
        assert_eq!(msgpack::decode::<Diagnostic>(&bytes).unwrap(), lint);
        let plain = Diagnostic {
            severity: Severity::Warning,
            message: "m".into(),
            ..Diagnostic::default()
        };
        let json = serde_json::to_value(&plain).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"severity": "warning", "message": "m"})
        );
    }

    #[test]
    fn version_request_round_trips_and_omits_empty() {
        let project = ProjectInfo {
            version: Some("2.1".into()),
            versioning: Some(VersionRequest {
                aliases: Some(vec!["latest".into()]),
                default: None,
                title: None,
            }),
            output_dir: Some("/site/out".into()),
            ..ProjectInfo::default()
        };
        let bytes = msgpack::encode(&project).unwrap();
        let back: ProjectInfo = msgpack::decode(&bytes).unwrap();
        assert_eq!(back, project);
        let json = serde_json::to_value(&project).unwrap();
        assert_eq!(
            json["versioning"],
            serde_json::json!({"aliases": ["latest"]})
        );
        assert_eq!(json["output_dir"], "/site/out");
    }

    #[test]
    fn command_round_trips() {
        let params = CommandParams {
            name: "rst-linter".into(),
            args: vec!["--fix".into(), "docs".into()],
            cwd: "/p/docs".into(),
        };
        let back: CommandParams = msgpack::decode(&msgpack::encode(&params).unwrap()).unwrap();
        assert_eq!(back, params);
        let json: CommandParams =
            serde_json::from_value(serde_json::to_value(&params).unwrap()).unwrap();
        assert_eq!(json, params);
        let result = CommandResult { exit_code: 3 };
        let back: CommandResult = msgpack::decode(&msgpack::encode(&result).unwrap()).unwrap();
        assert_eq!(back, result);
        assert_eq!(<request::Command as Request>::METHOD, "command");

        let none = serde_json::to_value(Capabilities::default()).unwrap();
        assert!(none.get("commands").is_none(), "{none}");
        let caps = Capabilities {
            commands: vec![CommandSpec {
                name: "rst-linter".into(),
                summary: "Lint reStructuredText files".into(),
                ..CommandSpec::default()
            }],
            ..Capabilities::default()
        };
        let back: Capabilities = msgpack::decode(&msgpack::encode(&caps).unwrap()).unwrap();
        assert_eq!(back, caps);
    }

    /// Peers of an older version neither send `each` nor expect it.
    #[test]
    fn commands_for_each_plugin() {
        let plain = serde_json::json!({"name": "fonts", "summary": "s"});
        let spec: CommandSpec = serde_json::from_value(plain.clone()).unwrap();
        assert!(!spec.each);
        assert_eq!(serde_json::to_value(&spec).unwrap(), plain);

        let each = serde_json::json!({"name": "fonts", "summary": "s", "each": true});
        let spec: CommandSpec = serde_json::from_value(each.clone()).unwrap();
        assert!(spec.each);
        assert_eq!(serde_json::to_value(&spec).unwrap(), each);
    }

    #[test]
    fn command_names() {
        assert!(valid_command_name("rst-linter"));
        assert!(valid_command_name("a2"));
        assert!(!valid_command_name("Rst"));
        assert!(!valid_command_name("-x"));
        assert!(!valid_command_name("2a"));
        assert!(!valid_command_name(""));
        assert!(!valid_command_name("a b"));
    }

    #[test]
    fn output_prefix_is_an_optional_capability() {
        let caps = Capabilities {
            output_prefix: Some("2.1".into()),
            ..Capabilities::default()
        };
        let json = serde_json::to_value(&caps).unwrap();
        assert_eq!(json["output_prefix"], "2.1");
        let none = serde_json::to_value(Capabilities::default()).unwrap();
        assert!(none.get("output_prefix").is_none());
    }

    #[test]
    fn file_entry_base_defaults_to_none() {
        let entry: FileEntry =
            serde_json::from_value(serde_json::json!({"path": "a", "content": {"bytes": []}}))
                .unwrap();
        assert_eq!(entry.base, None);
        assert_eq!(entry, FileEntry::new("a", FileContent::Bytes(vec![])));
        let outside = FileEntry::outside("versions.json", FileContent::Bytes(vec![]));
        assert_eq!(outside.base, Some(FileBase::Outside));
        let json = serde_json::to_value(&outside).unwrap();
        assert_eq!(json["base"], "outside");
        assert!(serde_json::to_value(&entry).unwrap().get("base").is_none());
    }

    #[test]
    fn files_shape_names_base_optional() {
        let json = serde_json::to_value(files_shape()).unwrap();
        assert_eq!(
            json["record"]["base"],
            serde_json::json!({"optional": {"enum": ["outside"]}})
        );
    }
    #[test]
    fn role_patterns_cover_a_domain() {
        let syntax = Syntax {
            roles: vec![
                RoleSyntax {
                    name: "kbd".into(),
                    ..RoleSyntax::default()
                },
                RoleSyntax {
                    name: "py:*".into(),
                    ..RoleSyntax::default()
                },
                RoleSyntax {
                    name: "py:func".into(),
                    ..RoleSyntax::default()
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
        assert!(
            !RoleSyntax {
                name: "*".into(),
                ..RoleSyntax::default()
            }
            .matches("kbd")
        );
    }

    #[test]
    fn compatible_follows_the_caret_rule() {
        use super::{PROTOCOL_VERSION, compatible};
        assert!(compatible("0.9.0", "0.9.2"));
        assert!(compatible("0.8.3", "0.8.0"));
        assert!(!compatible("0.8.0", "0.9.0"));
        assert!(!compatible("0.8.0", "1.0.0"));
        assert!(compatible("1.2.0", "1.0.5"));
        assert!(!compatible("1.0.0", "2.0.0"));
        assert!(!compatible("1.0-rc.7", "0.8.0"));
        assert!(!compatible("", "0.8.0"));
        assert!(!compatible("0.8", "0.8.0"));
        // A plugin that would drop what file a span is in.
        assert!(!compatible("0.9.1", PROTOCOL_VERSION));
        assert!(!compatible("0.10.2", PROTOCOL_VERSION));
        assert_eq!(PROTOCOL_VERSION, "0.11.1");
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
        round_trip(&HookDocumentParams {
            hook: "toc/apply".into(),
            document,
            format: FormatInfo::default(),
        });
    }

    #[test]
    fn hook_methods() {
        assert_eq!(<request::HookDocument as Request>::METHOD, "hook/document");
        assert_eq!(<request::HookProject as Request>::METHOD, "hook/project");
        assert_eq!(<request::Collection as Request>::METHOD, "collection");
    }

    #[test]
    fn empty_hook_document_result_is_an_empty_map() {
        assert_eq!(
            serde_json::to_value(HookDocumentResult::default()).unwrap(),
            serde_json::json!({})
        );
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
                stage: Stage::Layout,
                priority: 700,
                formats: vec![],
                reads: vec![Data::Node("heading".into())],
                writes: vec![],
            }],
            defines: Defines {
                nodes: vec![NodeDefinition {
                    name: "custom:box".into(),
                    is_override: false,
                    draws: vec![],
                }],
                directives: vec![Definition {
                    syntax: DirectiveSyntax::default(),
                    is_override: true,
                }],
                roles: vec![Definition {
                    syntax: RoleSyntax {
                        name: "py:*".into(),
                        ..RoleSyntax::default()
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
        assert_eq!(fragment.dialect_preset, None);
        let origin: Origin =
            serde_json::from_value(serde_json::json!({"source": "/a.rs"})).unwrap();
        assert_eq!(origin.offset, 0);
        assert_eq!(
            serde_json::to_value(&origin).unwrap(),
            serde_json::json!({"source": "/a.rs"})
        );
        let inline = Fragment {
            context: FragmentContext::Inline,
            ..Fragment::default()
        };
        assert_eq!(
            serde_json::to_value(inline).unwrap(),
            serde_json::json!({"context": "inline"})
        );
        let doxygen = Fragment {
            dialect_preset: Some("doxygen".into()),
            ..Fragment::default()
        };
        assert_eq!(
            serde_json::to_value(doxygen).unwrap(),
            serde_json::json!({"context": "block", "dialect_preset": "doxygen"})
        );
    }

    #[test]
    fn data_items_are_one_key_maps() {
        let items = vec![
            Data::Node("section".into()),
            Data::Directive("note".into()),
            Data::Role("py:*".into()),
            Data::Metadata("toc".into()),
            Data::Collection(CollectionItem {
                name: "html-assets".into(),
                shape: NamedShape::String.into(),
            }),
            Data::Documents(Empty {}),
        ];
        let json = serde_json::to_value(&items).unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                {"node": "section"}, {"directive": "note"}, {"role": "py:*"},
                {"metadata": "toc"},
                {"collection": {"name": "html-assets", "shape": "string"}},
                {"documents": {}}
            ])
        );
        assert_eq!(serde_json::from_value::<Vec<Data>>(json).unwrap(), items);
        assert!(serde_json::from_value::<Data>(serde_json::json!({"any": {}})).is_err());
        assert!(serde_json::from_value::<Data>(serde_json::json!({"export": "x"})).is_err());
    }

    #[test]
    fn hook_decl_requires_reads_and_writes() {
        let r: Result<HookDecl, _> = serde_json::from_value(serde_json::json!(
            {"id": "x", "scope": "document", "stage": "edit"}));
        assert!(r.is_err());
        let h: HookDecl = serde_json::from_value(serde_json::json!(
            {"id": "x", "scope": "document", "stage": "edit", "reads": [], "writes": []}))
        .unwrap();
        assert!(h.reads.is_empty() && h.writes.is_empty());
        let json = serde_json::to_value(&h).unwrap();
        assert_eq!(json["reads"], serde_json::json!([]));
        assert_eq!(json["writes"], serde_json::json!([]));
    }

    #[test]
    fn node_filter_lists_node_reads() {
        let h = HookDecl {
            id: "x".into(),
            scope: Scope::Document,
            stage: Stage::Draft,
            reads: vec![
                Data::Node("heading".into()),
                Data::Directive("note".into()),
                Data::Role("py:*".into()),
                Data::Metadata("m".into()),
                Data::Node("*".into()),
            ],
            writes: vec![],
            priority: DEFAULT_PRIORITY,
            formats: vec![],
        };
        assert_eq!(
            h.node_filter(),
            vec!["heading", "directive:note", "role:py:*"]
        );
    }

    #[test]
    fn kind_patterns_match() {
        assert_eq!(Data::Node("*".into()).kind_pattern().as_deref(), Some("*"));
        assert_eq!(
            Data::Role("py:func".into()).kind_pattern().as_deref(),
            Some("role:py:func")
        );
        assert_eq!(Data::Metadata("x".into()).kind_pattern(), None);
        assert!(kind_matches("*", "heading"));
        assert!(kind_matches("*", "role:py:func"));
        assert!(kind_matches("role:py:*", "role:py:func"));
        assert!(!kind_matches("role:py:*", "role:pyx:f"));
        assert!(!kind_matches("role:py:*", "role:py:"));
        assert!(kind_matches("directive:note", "directive:note"));
        assert!(!kind_matches("directive:note", "directive:notes"));
        assert!(!kind_matches("heading", "section"));
    }

    #[test]
    fn stage_wire_names_and_order() {
        use Stage::*;
        let names: Vec<String> = [Generate, Draft, Edit, Layout, Index, Audit]
            .iter()
            .map(|s| {
                serde_json::to_value(s)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(
            names,
            ["generate", "draft", "edit", "layout", "index", "audit"]
        );
        assert!(
            Generate < Draft && Draft < Edit && Edit < Layout && Layout < Index && Index < Audit
        );
    }

    #[test]
    fn priority_defaults_to_500_and_is_skipped_at_default() {
        let d: HookDecl = serde_json::from_value(serde_json::json!(
            {"id": "x", "scope": "document", "stage": "edit", "reads": [], "writes": []}
        ))
        .unwrap();
        assert_eq!(d.priority, DEFAULT_PRIORITY);
        assert_eq!(DEFAULT_PRIORITY, 500);
        assert_eq!(MAX_PRIORITY, 999);
        assert!(serde_json::to_value(&d).unwrap().get("priority").is_none());
        let d = HookDecl { priority: 700, ..d };
        assert_eq!(serde_json::to_value(&d).unwrap()["priority"], 700);
    }

    #[test]
    fn old_stage_name_is_rejected() {
        let err = serde_json::from_value::<Stage>(serde_json::json!("structure")).unwrap_err();
        assert!(err.to_string().contains("structure"));
    }

    #[test]
    fn parsers_declare_builtins_and_renderers_collections() {
        let parse = ParseCapability {
            extensions: vec!["rst".into()],
            builtins: Builtins::default(),
        };
        assert_eq!(
            serde_json::to_value(&parse).unwrap(),
            serde_json::json!({"extensions": ["rst"]})
        );
        let parse: ParseCapability = serde_json::from_value(serde_json::json!({
            "extensions": ["rst"],
            "builtins": {"directives": [{"name": "note", "content": "blocks"}],
                         "roles": [{"name": "kbd"}]}
        }))
        .unwrap();
        assert_eq!(parse.builtins.directives[0].name, "note");
        assert_eq!(parse.builtins.roles[0].name, "kbd");
        let render: RenderCapability =
            serde_json::from_value(serde_json::json!({"formats": [{"name": "html"}]})).unwrap();
        assert!(render.reads.is_empty() && render.writes.is_empty());
    }

    #[test]
    fn format_names() {
        for name in ["html", "pdf", "epub3", "one-page"] {
            assert!(RenderFormat::is_valid_name(name), "{name}");
        }
        for name in [
            "", "PDF", "3d", "-x", "a,b", "a/b", "..", "a.b", "a b", "\u{e9}",
        ] {
            assert!(!RenderFormat::is_valid_name(name), "{name}");
        }
    }

    #[test]
    fn a_book_renders_no_output() {
        let result: RenderResult = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(result, RenderResult::default());
    }

    #[test]
    fn a_format_has_defaults() {
        let read = |v| serde_json::from_value::<RenderFormat>(v).unwrap();
        let pdf = read(serde_json::json!({"name": "pdf"}));
        assert!(pdf.pages && !pdf.separate);
        assert_eq!(pdf, RenderFormat::from("pdf"));
        assert_eq!(
            serde_json::to_value(pdf.info()).unwrap(),
            serde_json::json!({"name": "pdf", "markup": "pdf"})
        );
        let book = read(serde_json::json!(
            {"name": "pdf", "markup": "typst", "pages": false}));
        assert!(!book.pages);
        assert_eq!(book.info().markup, "typst");
        assert_eq!(FormatInfo::default().name, "html");
    }

    #[test]
    fn format_is_a_read() {
        let item = Data::Format(Empty {});
        assert_eq!(
            serde_json::to_value(&item).unwrap(),
            serde_json::json!({"format": {}})
        );
        assert_eq!(item.kind_pattern(), None);
        let hook: HookDecl = serde_json::from_value(serde_json::json!({
            "id": "only", "scope": "document", "stage": "generate",
            "formats": ["pdf"], "reads": [{"format": {}}], "writes": []
        }))
        .unwrap();
        assert!(hook.reads_format() && hook.runs_for("pdf") && !hook.runs_for("html"));
        let any = HookDecl {
            formats: vec![],
            reads: vec![],
            ..hook
        };
        assert!(!any.reads_format() && any.runs_for("html"));
    }

    #[test]
    fn draw_answers_line_up() {
        let result = DrawResult {
            drawn: vec![
                None,
                Some(vec![Node::Raw(lsdocs_doctree::Raw {
                    format: "html".into(),
                    value: "<hr>".into(),
                    ..Default::default()
                })]),
            ],
            ..DrawResult::default()
        };
        let bytes = msgpack::encode(&result).unwrap();
        let back: DrawResult = msgpack::decode(&bytes).unwrap();
        assert_eq!(back, result);
    }

    #[test]
    fn unknown_scope_is_a_decode_error() {
        let r: Result<HookDecl, _> = serde_json::from_value(serde_json::json!(
            {"id": "x", "scope": "workspace", "stage": "edit"}));
        assert!(r.is_err());
    }

    #[test]
    fn override_is_spelled_override_on_the_wire() {
        let d = NodeDefinition {
            name: "custom:admonition".into(),
            is_override: true,
            draws: vec![],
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
                ..RoleSyntax::default()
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
    fn results_carry_entries() {
        let r: HookProjectResult = serde_json::from_value(serde_json::json!({
            "entries": {"html-assets": [{"path": "_assets/a.css", "kind": "css"}]},
            "diagnostics": [], "dependencies": []}))
        .unwrap();
        assert_eq!(r.entries["html-assets"].len(), 1);
        assert_eq!(
            serde_json::to_value(HookDocumentResult::default()).unwrap(),
            serde_json::json!({})
        );
        let render: RenderResult = serde_json::from_value(serde_json::json!({
            "output": [], "extension": "html",
            "entries": {"search": [{"title": "A"}]}}))
        .unwrap();
        assert_eq!(render.entries["search"].len(), 1);
    }

    #[test]
    fn entries_are_stamped_by_the_host() {
        let e = Entry {
            from: "icons".into(),
            source: None,
            value: serde_json::json!({"name": "fa:github"}),
        };
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            serde_json::json!({"from": "icons", "value": {"name": "fa:github"}})
        );
        let p = CollectionParams {
            name: "icons".into(),
            entries: vec![e],
            format: FormatInfo::default(),
        };
        let back: CollectionParams = msgpack::decode(&msgpack::encode(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        assert_eq!(<request::Collection as Request>::METHOD, "collection");
    }

    #[test]
    fn file_content_is_stash_or_bytes() {
        assert_eq!(
            serde_json::to_value(FileContent::Stash("i/a.svg".into())).unwrap(),
            serde_json::json!({"stash": "i/a.svg"})
        );
    }

    #[test]
    fn file_bytes_reach_an_entry_value_and_fit_the_files_shape() {
        let entry = FileEntry::new("_assets/a.css", FileContent::Bytes(b"a{}".to_vec()));
        // A result whose `files` entry carries `bin`, as a plugin sends it.
        let result = std::collections::BTreeMap::from([("files", vec![entry.clone()])]);
        let encoded =
            msgpack::encode(&std::collections::BTreeMap::from([("entries", result)])).unwrap();
        let decoded: HookProjectResult = msgpack::decode(&encoded).unwrap();
        let value = decoded.entries["files"][0].clone();
        assert!(shape::check(&value, &files_shape()).is_ok(), "{value}");
        let back: FileEntry = serde_json::from_value(value).unwrap();
        assert_eq!(back, entry);
    }

    #[test]
    fn initialized_carries_unread() {
        let p = InitializedParams {
            unread: vec!["html-assets".into()],
            ..InitializedParams::default()
        };
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json, serde_json::json!({"unread": ["html-assets"]}));
        assert_eq!(
            serde_json::from_value::<InitializedParams>(json).unwrap(),
            p
        );
        assert_eq!(
            serde_json::from_value::<InitializedParams>(serde_json::json!({})).unwrap(),
            InitializedParams::default()
        );
    }

    #[test]
    fn files_shape_requires_path_and_content() {
        assert!(shape::check(&serde_json::json!({"path": "a"}), &files_shape()).is_err());
        assert!(
            shape::check(
                &serde_json::json!({"path": "a", "content": {"stash": "x"}}),
                &files_shape()
            )
            .is_ok()
        );
    }

    #[test]
    fn pages_shape_fits_a_rendered_page() {
        let page = RenderedPage {
            source: "a.md".into(),
            path: "a.html".into(),
            metadata: Metadata::from([("title".into(), serde_json::json!("A"))]),
        };
        let value = serde_json::to_value(&page).unwrap();
        assert!(shape::check(&value, &pages_shape()).is_ok());
        assert_eq!((PAGES, FILES), ("pages", "files"));
    }

    #[test]
    fn initialize_sends_the_stash() {
        let p: InitializeParams = serde_json::from_value(serde_json::json!({
            "protocol_version": "0.8.0",
            "host": {"name": "lsdocs", "version": "0"},
            "stash": "/p/.lsdocs-cache/stash/icons"}))
        .unwrap();
        assert_eq!(p.stash, "/p/.lsdocs-cache/stash/icons");
    }

    #[test]
    fn collection_names() {
        assert!(Data::is_valid_collection_name("toc.collected"));
        assert!(Data::is_valid_collection_name("py-objects_2"));
        assert!(!Data::is_valid_collection_name(""));
        assert!(!Data::is_valid_collection_name("a b"));
        assert!(!Data::is_valid_collection_name("caf\u{e9}"));
    }
}
