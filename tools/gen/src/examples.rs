//! Example values for the fixtures. They should exercise every field shape:
//! present and absent optionals, nested nodes, binary data and free-form
//! values.

use std::collections::BTreeMap;

use lsdocs_doctree::{
    Admonition, Align, Anchor, BlockQuote, Caption, CodeBlock, Collapsible, Custom,
    DefinitionDescription, DefinitionList, DefinitionTerm, Directive, Document, Emphasis, Figure,
    FootnoteDefinition, FootnoteReference, Heading, Image, ImageAlign, InlineCode, LineBreak, Link,
    LinkTarget, List, ListItem, Math, Paragraph, PendingReference, Raw, Role, Section, Span,
    Strong, Subscript, Superscript, Table, TableCell, TableRow, ThematicBreak, text,
};
use lsdocs_protocol::{
    ArgumentSyntax, Builtins, CancelParams, Capabilities, CollectionItem, CollectionParams,
    CommandParams, CommandResult, CommandSpec, CompoundShape, ConfigInfo, ContentSyntax, Data,
    Defines, Definition, Diagnostic, DiagnosticsParams, DirectiveSyntax, DrawParams, DrawResult,
    Empty, Entry, Field, FileContent, FileEntry, Fix, FormatInfo, Fragment, FragmentContext,
    HookDecl, HookDocumentParams, HookDocumentResult, HookProjectParams, HookProjectResult,
    HostParseParams, HostRenderParams, InitializeParams, InitializeResult, InitializedParams,
    LogLevel, LogParams, NamedShape, NodeDefinition, OptionSpec, OptionSyntax, Origin,
    PROTOCOL_VERSION, ParseCapability, ParseParams, ParseResult, ProgramInfo, ProgressParams,
    ProjectInfo, RenderCapability, RenderFormat, RenderParams, RenderResult, RoleSyntax, Scope,
    Severity, SiteInfo, Stage, Syntax, TextEdit, VersionRequest,
};
use serde_json::json;

/// A document using every node kind.
pub fn document() -> Document {
    let mut doc = Document::new("guide/getting-started.md");
    doc.metadata
        .insert("title".into(), json!("Getting started"));
    doc.metadata
        .insert("tags".into(), json!(["intro", "setup"]));
    doc.metadata.insert("weight".into(), json!(10));

    // The files of an included page and a doc comment.
    doc.add_source("shared/options.md");
    let api = doc.add_source("/home/me/project/src/api.py");

    let cell = |s: &str| {
        TableCell {
            children: vec![text(s)],
            ..TableCell::default()
        }
        .into()
    };

    doc.children = vec![
        Section {
            span: Some(Span::new(0, 412)),
            id: Some("getting-started".into()),
            children: vec![
                Heading {
                    span: Some(Span::new(0, 17)),
                    level: 1,
                    id: None,
                    children: vec![text("Getting started")],
                }
                .into(),
                Paragraph {
                    span: Some(Span::new(19, 98)),
                    children: vec![
                        text("Install "),
                        InlineCode {
                            value: "lsdocs".into(),
                            ..InlineCode::default()
                        }
                        .into(),
                        text(", then read the "),
                        Link {
                            url: "../reference/config.md".into(),
                            title: Some("Configuration reference".into()),
                            target: Some(LinkTarget {
                                document: Some("reference/config.md".into()),
                                anchor: Some("options".into()),
                                label: None,
                                url: None,
                            }),
                            children: vec![
                                Emphasis {
                                    children: vec![text("config")],
                                    ..Emphasis::default()
                                }
                                .into(),
                            ],
                            ..Link::default()
                        }
                        .into(),
                        text(" docs"),
                        FootnoteReference {
                            label: "1".into(),
                            ..FootnoteReference::default()
                        }
                        .into(),
                        text(". See "),
                        Link {
                            url: String::new(),
                            target: Some(LinkTarget {
                                label: Some("install-steps".into()),
                                ..LinkTarget::default()
                            }),
                            ..Link::default()
                        }
                        .into(),
                        text(", where "),
                        Math {
                            value: "n \\ge 1".into(),
                            ..Math::default()
                        }
                        .into(),
                        text("."),
                        LineBreak::default().into(),
                        Strong {
                            children: vec![text("Note:")],
                            ..Strong::default()
                        }
                        .into(),
                        text(" Unicode is fine — ✓."),
                        text(" H"),
                        Subscript {
                            children: vec![text("2")],
                            ..Subscript::default()
                        }
                        .into(),
                        text("O, x"),
                        Superscript {
                            children: vec![text("2")],
                            ..Superscript::default()
                        }
                        .into(),
                    ],
                }
                .into(),
                List {
                    ordered: true,
                    start: Some(3),
                    children: vec![
                        ListItem {
                            checked: Some(true),
                            children: vec![text("Install")],
                            ..ListItem::default()
                        }
                        .into(),
                        ListItem {
                            children: vec![text("Configure")],
                            ..ListItem::default()
                        }
                        .into(),
                    ],
                    ..List::default()
                }
                .into(),
                BlockQuote {
                    children: vec![
                        Paragraph {
                            children: vec![text("Quoted.")],
                            ..Paragraph::default()
                        }
                        .into(),
                    ],
                    ..BlockQuote::default()
                }
                .into(),
                CodeBlock {
                    language: Some("toml".into()),
                    info: Some("title=\"lsdocs.toml\"".into()),
                    value: "[site]\ntitle = \"Docs\"\n".into(),
                    ..CodeBlock::default()
                }
                .into(),
                CodeBlock {
                    language: Some("cpp".into()),
                    value: "Path root();".into(),
                    children: vec![
                        PendingReference {
                            domain: "cpp".into(),
                            role: "any".into(),
                            target: "docs::Path".into(),
                            explicit: true,
                            optional: true,
                            children: vec![text("Path")],
                            ..PendingReference::default()
                        }
                        .into(),
                        text(" root();"),
                    ],
                    ..CodeBlock::default()
                }
                .into(),
                Table {
                    align: vec![Align::Left, Align::None, Align::Right],
                    children: vec![
                        TableRow {
                            header: true,
                            children: vec![cell("Key"), cell("Type"), cell("Default")],
                            ..TableRow::default()
                        }
                        .into(),
                        TableRow {
                            children: vec![
                                TableCell {
                                    header: true,
                                    children: vec![text("title")],
                                    ..TableCell::default()
                                }
                                .into(),
                                TableCell {
                                    colspan: Some(2),
                                    children: vec![text("string, no default")],
                                    ..TableCell::default()
                                }
                                .into(),
                            ],
                            ..TableRow::default()
                        }
                        .into(),
                    ],
                    ..Table::default()
                }
                .into(),
                ThematicBreak::default().into(),
                Figure {
                    id: Some("arch".into()),
                    width: Some("60%".into()),
                    align: Some(Align::Center),
                    children: vec![
                        Image {
                            url: "img/arch.svg".into(),
                            alt: "Architecture".into(),
                            width: Some("400px".into()),
                            height: Some("50%".into()),
                            align: Some(ImageAlign::Middle),
                            ..Image::default()
                        }
                        .into(),
                        Caption {
                            children: vec![text("How the pieces fit.")],
                            ..Caption::default()
                        }
                        .into(),
                    ],
                    ..Figure::default()
                }
                .into(),
                Anchor {
                    id: "install-steps".into(),
                    ..Anchor::default()
                }
                .into(),
                Admonition {
                    kind: "tip".into(),
                    title: Some("Before you start".into()),
                    collapsible: Some(Collapsible::Closed),
                    children: vec![
                        DefinitionList {
                            children: vec![
                                DefinitionTerm {
                                    children: vec![text("Host")],
                                    ..DefinitionTerm::default()
                                }
                                .into(),
                                DefinitionDescription {
                                    children: vec![text("Runs the build.")],
                                    ..DefinitionDescription::default()
                                }
                                .into(),
                            ],
                            ..DefinitionList::default()
                        }
                        .into(),
                    ],
                    ..Admonition::default()
                }
                .into(),
                Math {
                    value: "E = mc^2".into(),
                    display: true,
                    ..Math::default()
                }
                .into(),
                FootnoteDefinition {
                    label: "1".into(),
                    children: vec![text("Or any version since 0.1.")],
                    ..FootnoteDefinition::default()
                }
                .into(),
                Raw {
                    format: "html".into(),
                    value: "<details>".into(),
                    ..Raw::default()
                }
                .into(),
                Custom {
                    kind: "admonition".into(),
                    attrs: BTreeMap::from([
                        ("style".into(), json!("warning")),
                        ("numbered".into(), json!(false)),
                    ]),
                    children: vec![text("Back up first.")],
                    ..Custom::default()
                }
                .into(),
                Directive {
                    name: "versionadded".into(),
                    argument: Some("2.0".into()),
                    options: BTreeMap::from([("class".into(), json!("new"))]),
                    content: Some("The `--fast` flag.".into()),
                    children: vec![
                        Paragraph {
                            children: vec![
                                text("The "),
                                Role {
                                    name: "option".into(),
                                    // Said in the doc comment.
                                    span: Some(Span::new(24, 40).in_source(api)),
                                    text: "--fast".into(),
                                    children: vec![text("--fast")],
                                }
                                .into(),
                                text(" flag."),
                            ],
                            ..Paragraph::default()
                        }
                        .into(),
                    ],
                    ..Directive::default()
                }
                .into(),
            ],
        }
        .into(),
    ];
    doc
}

/// One example value per message part.
pub struct Messages {
    pub initialize_params: InitializeParams,
    pub initialize_result: InitializeResult,
    pub parse_params: ParseParams,
    pub parse_result: ParseResult,
    pub host_parse_params: HostParseParams,
    pub host_parse_result: ParseResult,
    pub render_params: RenderParams,
    pub render_result: RenderResult,
    pub draw_params: DrawParams,
    pub host_render_params: HostRenderParams,
    pub host_render_result: DrawResult,
    pub draw_result: DrawResult,
    pub command_params: CommandParams,
    pub command_result: CommandResult,
    pub hook_document_params: HookDocumentParams,
    pub hook_document_result: HookDocumentResult,
    pub hook_project_params: HookProjectParams,
    pub hook_project_result: HookProjectResult,
    pub collection_params: CollectionParams,
    pub initialized: InitializedParams,
    pub cancel: CancelParams,
    pub log: LogParams,
    pub progress: ProgressParams,
    pub diagnostics: DiagnosticsParams,
}

impl Messages {
    pub fn new() -> Self {
        let doc = document();
        let warning = Diagnostic {
            severity: Severity::Warning,
            message: "link target `../reference/config.md` not found".into(),
            source: Some(doc.source.clone()),
            span: Some(Span::new(60, 97)),
            code: Some("broken-link".into()),
            ..Diagnostic::default()
        };
        let typst = FormatInfo {
            name: "pdf".into(),
            markup: "typst".into(),
        };
        let custom = |kind: &str, label: &str| -> lsdocs_doctree::Node {
            Custom {
                kind: kind.into(),
                attrs: BTreeMap::from([("color".to_owned(), json!("primary"))]),
                children: vec![text(label)],
                ..Custom::default()
            }
            .into()
        };
        let button = custom("button", "Install");
        let keys = custom("keys", "Ctrl+C");
        let raw = |value: &str| -> lsdocs_doctree::Node {
            Raw {
                format: "typst".into(),
                value: value.into(),
                ..Raw::default()
            }
            .into()
        };
        let drawn = vec![raw("#box(stroke: 1pt)["), text("Install"), raw("]")];
        Self {
            initialize_params: InitializeParams {
                protocol_version: PROTOCOL_VERSION.into(),
                host: ProgramInfo {
                    name: "lsdocs".into(),
                    version: "0.1.0".into(),
                },
                project: ProjectInfo {
                    name: Some("My Project".into()),
                    version: Some("2.1".into()),
                    root: Some("/home/me/my-docs".into()),
                    source_dir: Some("/home/me/my-docs/docs".into()),
                    files: vec!["guide.md".into(), "img/logo.svg".into(), "index.md".into()],
                    output_dir: Some("/home/me/my-docs/site".into()),
                    versioning: Some(VersionRequest {
                        aliases: Some(vec!["latest".into()]),
                        default: Some(true),
                        title: None,
                    }),
                },
                site: SiteInfo {
                    title: Some("My Docs".into()),
                    base_url: Some("/docs/".into()),
                },
                config: ConfigInfo {
                    dir: "/home/me/my-docs/.config".into(),
                    name: "toc".into(),
                },
                stash: "/home/me/my-docs/.lsdocs-cache/stash/toc".into(),
            },
            initialize_result: InitializeResult {
                protocol_version: PROTOCOL_VERSION.into(),
                plugin: ProgramInfo {
                    name: "transform-toc".into(),
                    version: "0.1.0".into(),
                },
                capabilities: Capabilities {
                    parse: Some(ParseCapability {
                        extensions: vec!["md".into(), "markdown".into()],
                        builtins: Builtins {
                            directives: vec![DirectiveSyntax {
                                name: "eval-rst".into(),
                                content: ContentSyntax::Text,
                                ..DirectiveSyntax::default()
                            }],
                            roles: vec![],
                        },
                    }),
                    render: Some(RenderCapability {
                        formats: vec![
                            RenderFormat::from("html"),
                            RenderFormat {
                                name: "pdf".into(),
                                markup: Some("typst".into()),
                                separate: true,
                                pages: false,
                            },
                        ],
                        reads: vec![Data::Collection(CollectionItem {
                            name: "html-assets".into(),
                            shape: CompoundShape::Record(
                                [
                                    (
                                        "path".to_owned(),
                                        Field::Required(NamedShape::OutputPath.into()),
                                    ),
                                    (
                                        "kind".to_owned(),
                                        Field::Required(
                                            CompoundShape::Enum(vec!["css".into(), "js".into()])
                                                .into(),
                                        ),
                                    ),
                                ]
                                .into_iter()
                                .collect(),
                            )
                            .into(),
                        })],
                        writes: vec![],
                    }),
                    max_concurrency: Some(1),
                    cache: Some("template:3f9a2c".into()),
                    output_prefix: Some("2.1".into()),
                    hooks: vec![
                        HookDecl {
                            id: "toc".into(),
                            scope: Scope::Document,
                            stage: Stage::Layout,
                            priority: 700,
                            formats: vec!["html".into()],
                            reads: vec![
                                Data::Node("section".into()),
                                Data::Node("heading".into()),
                                Data::Directive("contents".into()),
                            ],
                            writes: vec![Data::Metadata("toc".into())],
                        },
                        HookDecl {
                            id: "index".into(),
                            scope: Scope::Project,
                            stage: Stage::Generate,
                            priority: lsdocs_protocol::DEFAULT_PRIORITY,
                            formats: vec![],
                            reads: vec![Data::Format(Empty {})],
                            writes: vec![Data::Documents(Empty {})],
                        },
                    ],
                    defines: Defines {
                        nodes: vec![NodeDefinition {
                            name: "custom:button".into(),
                            draws: vec!["html".into(), "typst".into()],
                            ..NodeDefinition::default()
                        }],
                        directives: vec![],
                        roles: vec![Definition {
                            syntax: RoleSyntax {
                                name: "py:*".into(),
                                ..RoleSyntax::default()
                            },
                            is_override: false,
                        }],
                    },
                    commands: vec![
                        CommandSpec {
                            name: "rst-linter".into(),
                            summary: "Lint reStructuredText files".into(),
                            each: false,
                        },
                        CommandSpec {
                            name: "fonts".into(),
                            summary: "List the fonts of the output, or update them".into(),
                            each: true,
                        },
                    ],
                },
                config_files: vec!["lsdocs/toc/settings.toml".into()],
            },
            parse_params: ParseParams {
                source: doc.source.clone(),
                text: "# Getting started\n\nInstall `lsdocs`, ...\n".into(),
                syntax: example_syntax(),
                fragment: None,
                origin: None,
            },
            parse_result: ParseResult {
                document: doc.clone(),
                diagnostics: vec![],
                dependencies: vec!["docs/snippets/install.sh".into()],
            },
            host_parse_params: HostParseParams {
                extension: "md".into(),
                parser: Some("markdown".into()),
                source: "api/lsdocs.md".into(),
                text: "Builds the *site*.".into(),
                fragment: Some(Fragment {
                    context: FragmentContext::Block,
                    dialect_preset: Some("doxygen".into()),
                }),
                origin: Some(Origin {
                    source: "/home/me/my-docs/src/lib.rs".into(),
                    offset: 1204,
                    ..Origin::default()
                }),
            },
            host_parse_result: ParseResult {
                document: {
                    let mut d = Document::new("api/lsdocs.md");
                    d.children = vec![
                        Paragraph {
                            span: Some(Span::new(0, 18)),
                            children: vec![text("Builds the site.")],
                        }
                        .into(),
                    ];
                    d
                },
                diagnostics: vec![],
                dependencies: vec![],
            },
            command_params: CommandParams {
                name: "rst-linter".into(),
                args: vec!["--fix".into(), "guide".into()],
                cwd: "/home/me/project/docs".into(),
            },
            command_result: CommandResult { exit_code: 0 },
            render_params: RenderParams {
                document: doc.clone(),
                format: FormatInfo::default(),
            },
            render_result: RenderResult {
                output: "<h1 id=\"getting-started\">Getting started</h1>\n"
                    .as_bytes()
                    .to_vec(),
                extension: "html".into(),
                diagnostics: vec![],
                entries: BTreeMap::from([(
                    "search".into(),
                    vec![json!({"title": "Getting started", "words": 2})],
                )]),
                dependencies: vec!["assets/logo.svg".into()],
            },
            draw_params: DrawParams {
                format: typst.clone(),
                source: doc.source.clone(),
                nodes: vec![button.clone(), keys.clone()],
            },
            host_render_params: HostRenderParams {
                format: typst.clone(),
                source: doc.source.clone(),
                nodes: vec![button, keys.clone()],
                keep: vec!["custom:icon".into()],
            },
            host_render_result: DrawResult {
                // Nobody draws `keys` here: it is there itself.
                drawn: vec![Some(drawn.clone()), Some(vec![keys])],
                files: vec![FileEntry::new(
                    "_icons/arrow.svg",
                    FileContent::Stash(
                        "/home/me/my-docs/.lsdocs-cache/stash/extras/arrow.svg".into(),
                    ),
                )],
                diagnostics: vec![],
                dependencies: vec!["assets/arrow.svg".into()],
            },
            draw_result: DrawResult {
                drawn: vec![Some(drawn), None],
                files: vec![FileEntry::new(
                    "_icons/arrow.svg",
                    FileContent::Stash("arrow.svg".into()),
                )],
                diagnostics: vec![],
                dependencies: vec!["assets/arrow.svg".into()],
            },
            hook_document_params: HookDocumentParams {
                hook: "toc".into(),
                document: doc.clone(),
                format: FormatInfo::default(),
            },
            hook_document_result: HookDocumentResult {
                document: None,
                metadata: Some(BTreeMap::from([
                    ("toc".into(), json!([{"id": "getting-started", "level": 1}])),
                    ("draft".into(), json!(null)),
                ])),
                entries: BTreeMap::from([(
                    "headings".into(),
                    vec![json!({"id": "getting-started", "level": 1})],
                )]),
                diagnostics: vec![
                    warning.clone(),
                    // In the second of the document's `sources`.
                    Diagnostic {
                        severity: Severity::Warning,
                        message: "no target for `std:option` `--fast`".into(),
                        span: Some(Span::new(24, 40).in_source(1)),
                        code: Some("missing-reference".into()),
                        ..Diagnostic::default()
                    },
                ],
                dependencies: vec![],
            },
            hook_project_params: HookProjectParams {
                hook: "index".into(),
                format: typst,
            },
            hook_project_result: HookProjectResult {
                entries: BTreeMap::from([(
                    "files".into(),
                    vec![json!({"path": "sitemap.xml", "content": {"stash": "sitemap.xml"}})],
                )]),
                documents: vec![{
                    let mut index = Document::new("genindex.md");
                    index.metadata.insert("nav_exclude".into(), json!(true));
                    index.children = vec![
                        Heading {
                            level: 1,
                            children: vec![text("Index")],
                            ..Heading::default()
                        }
                        .into(),
                    ];
                    index
                }],
                diagnostics: vec![],
                dependencies: vec![],
            },
            collection_params: CollectionParams {
                name: "headings".into(),
                entries: vec![Entry {
                    from: "transform-toc".into(),
                    source: Some("guide.md".into()),
                    value: json!({"id": "getting-started", "level": 1}),
                }],
                format: FormatInfo::default(),
            },
            initialized: InitializedParams {
                unread: vec!["html-assets".into()],
                site: Some(SiteInfo {
                    title: Some("My Docs".into()),
                    base_url: Some("/docs/2.1/".into()),
                }),
                output_prefix: Some("2.1".into()),
                drawn: BTreeMap::from([("html".into(), vec!["custom:button".into()])]),
            },
            cancel: CancelParams { id: 42 },
            log: LogParams {
                level: LogLevel::Debug,
                message: "building toc".into(),
            },
            progress: ProgressParams {
                message: "rendering".into(),
                percentage: Some(50),
            },
            diagnostics: DiagnosticsParams {
                diagnostics: vec![
                    warning,
                    Diagnostic {
                        severity: Severity::Info,
                        message: "trailing whitespace: remove it".into(),
                        source: Some("guide/install.rst".into()),
                        span: Some(Span::new(12, 14)),
                        code: Some("trailing-whitespace".into()),
                        fixes: vec![Fix {
                            message: "remove the trailing whitespace".into(),
                            edits: vec![TextEdit {
                                span: Span::new(12, 14),
                                text: String::new(),
                            }],
                            safe: true,
                        }],
                        lint: true,
                    },
                    Diagnostic {
                        severity: Severity::Error,
                        message: "plugin crashed".into(),
                        ..Diagnostic::default()
                    },
                ],
            },
        }
    }
}

/// A directive and a role, as a plugin declares them and parsers get them.
fn example_syntax() -> Syntax {
    Syntax {
        directives: vec![DirectiveSyntax {
            name: "versionadded".into(),
            required_arguments: 1,
            final_argument_whitespace: true,
            argument: ArgumentSyntax::Text,
            options: [
                ("class".to_owned(), OptionSyntax::Value.into()),
                (
                    "hidden".to_owned(),
                    OptionSpec {
                        kind: OptionSyntax::Flag,
                        description: Some("Leave the note out of the page.".into()),
                    },
                ),
            ]
            .into(),
            content: ContentSyntax::Blocks,
            description: Some("The version in which a feature was added.".into()),
            ..DirectiveSyntax::default()
        }],
        roles: vec![RoleSyntax {
            name: "kbd".into(),
            description: Some("A key or a key combination.".into()),
        }],
    }
}
