# lsdocs wire protocol

Status: **release candidate, protocol version `1.0-rc.2`**. See
[Versions](#versions) for what may still change.

This document describes the bytes exchanged between the lsdocs host and a
plugin. It is enough to write a plugin in any language without the official
bindings. The message *contents* (params and results) are described by the
JSON Schemas in [`schema/protocol/`](../schema/protocol), the document tree
by [`schema/doctree/document.json`](../schema/doctree/document.json), and
[`fixtures/`](../fixtures) has an encoded example of each (MessagePack, with
a JSON twin), for testing a decoder.

A build parses source files into document trees, runs **hooks** over
them, renders the trees into output files, and then runs the hooks that
make files from every rendered page. A hook is something a plugin does
during the build and declares at `initialize`: what it runs on, when,
and what data it reads and writes. The host draws the build as a graph
from those declarations and schedules it. A plugin is a program that
answers requests for any of these; the host discovers files, runs the
build, and writes the output.

## Versions

The protocol version is `MAJOR.MINOR`, with `-rc.N` appended for a release
candidate (`1.0-rc.2`). The host and the plugin each state theirs in the
handshake; the host ends the session if they are not compatible:

- Two release versions are compatible if their major versions are equal.
- A release candidate is compatible only with the very same version.
  Anything may change between candidates; plugins built against one are
  rebuilt for the next and for the release.

Within a major version, changes only add things older peers can ignore:

- new optional fields (receivers ignore fields they do not know, and treat
  a missing optional field as absent);
- new optional capability fields, and new methods or notifications that are
  only sent to a peer that announced support for them;
- new diagnostic codes, new log levels' meanings within the existing set.

These need a new major version: removing or renaming a method or field,
changing a field's type or meaning, making an optional field required,
and adding a node kind to the document tree (older plugins would fail to
decode it; plugin-specific content uses `custom` nodes instead).

The schemas and fixtures in this repository describe the version stated
above.

## Running a plugin

A project's `lsdocs.toml` lists its plugins in order:

```toml
[[plugins]]
name = "mermaid"                     # used in logs and diagnostics
command = ["./bin/mermaid-plugin"]   # program and arguments
transport = "stdio"                  # or "pipe"; default "stdio"
files = ["diagrams/**"]              # optional: source globs it handles
overrides = [{ directive = "note" }] # optional: see "Definitions and overrides"
```

`overrides` marks definitions of this plugin as overrides (see
[Definitions and overrides](#definitions-and-overrides)): here, that the
plugin's `note` directive replaces another plugin's. Each item names one
thing: `{ node = "custom:x" }`, `{ directive = "name" }` or
`{ role = "name" }`.

Its settings are not there but in its own files under `.config/` (see
[Configuration](#configuration)).

`command` may be replaced by `runtime = "python"` with `module` (run as
`python -m <module>`; the interpreter is `LSDOCS_PYTHON` if set) or
`runtime = "node"` with `entry` (run as `node <entry>`; `LSDOCS_NODE` if
set). First-party plugins use `builtin = "<name>"` and run inside the host.

The host starts the program with the project directory (where `lsdocs.toml`
is) as its working directory. The plugin's stderr is passed through to the
user, so it is the place for stray output. The plugin has 30 seconds to
answer `initialize`, and 5 seconds to exit after `exit` before it is
killed.

## Transports

A plugin talks to the host over one of:

| Transport | How it is set up |
|---|---|
| `stdio` (default) | The host launches the plugin and uses its stdin and stdout. |
| `pipe` | The host creates a named pipe (Windows) or unix socket and launches the plugin with its name in the `LSDOCS_PIPE` environment variable. The plugin connects to it. |

**With `stdio`, stdout belongs to the protocol.** Anything else written to
stdout corrupts the stream and ends the connection. Plugins must send logs
and stray output to stderr (or use the `log` notification). The official
bindings redirect stdout to stderr for you.

## Framing

The stream is a sequence of frames. Each frame is:

```
+----------------------+---------------------------+
| length: u32, big end | payload: `length` bytes   |
+----------------------+---------------------------+
```

The payload is exactly one MessagePack value: a message, below. The default
maximum payload is 64 MiB. A receiver drops the connection when a frame
exceeds its limit, since the stream cannot be resynchronized.

## Messages

Messages follow [msgpack-rpc](https://github.com/msgpack-rpc/msgpack-rpc/blob/master/spec.md):

| Message | Encoding |
|---|---|
| Request | `[0, id, method, params]` |
| Response | `[1, id, error, result]` |
| Notification | `[2, method, params]` |

- `id` is an unsigned 32-bit integer chosen by the sender of the request,
  unique among that sender's requests still awaiting a response. Each side
  numbers its own requests independently.
- `method` is a string, e.g. `"parse"` or `"hook/document"`.
- `params` is an **array of arguments**, as msgpack-rpc requires. Every
  lsdocs method takes either no argument (`[]`, for methods whose params are
  empty) or exactly one: the params map described by the method's schema.
- A response has `error` = nil and the `result` on success, or an error map
  and `result` = nil on failure. A method with no result returns nil.

Either side may send requests and notifications at any time after the
handshake. Responses may arrive in any order: the host sends a plugin up
to its `max_concurrency` requests at once (by default, one per CPU).

### Encoding rules

These keep messages readable from any language and let fields be added
without breaking older peers:

- Structs are **maps keyed by field name**, never positional arrays.
- Field names are `snake_case`.
- Optional fields are omitted when absent. Receivers must treat a missing
  optional field as absent and **ignore unknown fields**.
- Enums without data are strings (`"warning"`). Document nodes are maps with
  a `"type"` field naming the node kind.
- Binary data (render output, extra files) is MessagePack `bin`.
- MessagePack extension types are not used.

## Methods

Params and results are in `schema/protocol/<name>.params.json` and
`<name>.result.json`, where `<name>` is the method with `/` replaced by `.`
(`hook/document` is `hook.document`).

| Method | Kind | Direction | Params | Result |
|---|---|---|---|---|
| `initialize` | request | host -> plugin | `initialize.params` | `initialize.result` |
| `initialized` | notification | host -> plugin | none | |
| `parse` | request | host -> plugin | `parse.params` | `parse.result` |
| `hook/document` | request | host -> plugin | `hook.document.params` | `hook.document.result` |
| `hook/project` | request | host -> plugin | `hook.project.params` | `hook.project.result` |
| `export` | request | host -> plugin | `export.params` | nil |
| `render` | request | host -> plugin | `render.params` | `render.result` |
| `host/parse` | request | plugin -> host | `host.parse.params` | `host.parse.result` |
| `shutdown` | request | host -> plugin | none | nil |
| `exit` | notification | host -> plugin | none | |
| `$/cancel` | notification | either | `cancel.params` | |
| `log` | notification | plugin -> host | `log.params` | |
| `progress` | notification | plugin -> host | `progress.params` | |
| `diagnostics` | notification | plugin -> host | `diagnostics.params` | |

A plugin answers a request it does not handle with error -32601.

### Capabilities

The `initialize` result says which requests the plugin takes. A
capability the plugin does not have is omitted:

| Capability | Fields | Meaning |
|---|---|---|
| `parse` | `extensions` | File extensions (without the dot) the plugin parses. The first parser in config order that takes a file's extension (and whose `files` globs match) parses it. Files no parser takes are copied to the output. |
| `render` | `formats` | Output formats (`"html"`). The first renderer renders every document in its first format. |
| `hooks` | | The hooks the plugin runs; see [Hooks](#hooks). |
| `max_concurrency` | | Most requests it handles at once. |
| `cache` | | See [Caching](#caching). |
| `defines` | `nodes`, `directives`, `roles` | Node kinds, directives and roles the plugin defines; see [Definitions and overrides](#definitions-and-overrides). |

## Lifecycle

1. Host -> plugin request `initialize`, with the host's protocol version,
   the project (its name and version, its directory, the source
   directory, every source file),
   the site (title, base URL) and `config` (see
   [Configuration](#configuration)). The plugin answers with its protocol
   version, name, version, capabilities and the `config_files` it read its
   settings from. The host ends the connection if the versions are not
   compatible.
2. Host -> plugin notification `initialized`.
3. The build, in this order:

   1. `parse` for each file the plugin parses: its path (relative to the
      source directory, `/` separators), its text, and the `syntax` every
      plugin defined. The result is the document and any diagnostics.
   2. The host then normalizes every document (see
      [Document shape](#document-shape)).
   3. The hooks of the stages `structure`, `resolve` and `decorate`, in
      the order of the build graph and as it allows in parallel, by
      `hook/document` and `hook/project` (see [Hooks](#hooks) and
      [Running the graph](#running-the-graph)). Link targets are set
      again after a hook that writes links.
   4. Every `pending_reference` still in a document is replaced by its
      children (or by its `target` text when it has none), with a
      `missing-reference` warning.
   5. `render` for each document, by the first plugin (in config order)
      with render `formats`, in its first format.
   6. The `assemble` hooks, which read the `pages` export: every page
      rendered. They return files no single page makes, such as a
      sitemap. The host writes every plugin's files; a file whose path
      is not a safe relative path, or is taken (by a page, a copied file
      or an earlier plugin's file), is dropped with an error diagnostic.

   The plugin may send `log`, `progress` and `diagnostics` notifications at
   any time. While it handles a phase request it may send `host/parse`
   requests, `parse` included: the host parses the text with the parser
   named by `parser`, or else the first parser (in config order) taking
   files of the given `extension` (`files` globs are not consulted),
   giving it the defined syntax and any `fragment` and `origin`, and
   answers with that parser's result, not normalized. A plugin uses it
   for text in a markup it does not parse itself, such as doc comments or
   an included file in another markup; see [Fragments](#fragments).
   The host cannot tell which request a `host/parse` is made for, so it
   does not limit how deep they nest: a parser that hands included files
   to other parsers guards against include cycles itself. (A plugin that
   parses and asks for its own extension while at its `max_concurrency`
   would wait forever, as would two parsers asking each other while both
   are at theirs.)
4. Host -> plugin request `shutdown`, then notification `exit`. The plugin
   exits; closing the stream also ends the session.

A host may keep a session open across several builds (`lsdocs serve`
does): phase requests then repeat after the first build, without a new
`initialize`. When source files are added or removed, the host restarts
the plugins, since `initialize` lists the files.

## Hooks

A hook is declared in the `hooks` capability of the `initialize` result.
Each hook has:

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Unique within the plugin, e.g. `"toc"`. Referenced as `<plugin name>/<id>`; requests name the hook by `id` alone. |
| `scope` | yes | `"document"`: called once per document. `"project"`: called once, after everything it reads is complete. A host that does not know a scope ends the session at `initialize`. |
| `stage` | yes | One of the stages below. |
| `reads` | no | Data items. Omitted means `[{"any": {}}]`. |
| `writes` | no | Data items. Omitted means `[{"any": {}}]`. |
| `before`, `after` | no | Hook references (`"<plugin>/<id>"`) or `"<plugin>/*"`. A reference to a plugin that is not configured is ignored; one naming a hook a configured plugin does not have is ignored with a warning. |

The plugin name in a reference is the plugin's own name (`plugin.name` in
its `initialize` result), not its name in `lsdocs.toml`, so references
survive renaming in config. A reference matches every instance of that
plugin.

### Data

A data item is a one-key map:

| Item | Wire | Example |
|---|---|---|
| Node kind | `{"node": "<kind>"}` | `{"node": "section"}`, `{"node": "custom:mermaid"}` |
| Metadata key | `{"metadata": "<key>"}` | `{"metadata": "toc"}` |
| Export | `{"export": "<name>"}` | `{"export": "py-objects"}` |
| Document set | `{"documents": {}}` | written by a hook that generates documents |
| Everything | `{"any": {}}` | see [Undeclared](#undeclared) |

Node kinds are named as in the document tree (`"heading"`,
`"custom:<kind>"`). An **export** is named data a hook produces for other
hooks, of its own plugin or others: an inventory of objects, a set of
labels. Export names are non-empty, made of ASCII letters, digits, `-`,
`_` and `.`, and global to the project. The host provides one export of
its own, `pages` (see Stages); no hook may write it, and only `assemble`
hooks may read it.

Which documents a document hook is sent: those containing a node kind
named in its `reads` (as the document is when the hook's turn comes), or
every document if its `reads` names no node kind. `any` does not count as
naming one, so `[{"any": {}}, {"node": "heading"}]` relates the hook to
everything but is only sent documents with a heading.

Exports are delivered (see Running the graph) only when named in `reads`;
`any` alone delivers none.

### Stages

In order:

| Stage | Before render | For |
|---|---|---|
| `structure` | yes | Shape the tree and the document set: sections, toctrees, generated documents, numbering. |
| `resolve` | yes | Turn references into links, collect and use inventories. |
| `decorate` | yes | Presentation derived from the finished tree: toc, nav, highlighting. |
| `assemble` | no, after render | Project files made from every rendered page: a sitemap, a search index. |

`assemble` hooks have `project` scope only and read the `pages` export:
a list with one entry per rendered page: the parsed documents in their
existing order, then the generated ones, in the order of the hooks that
generated them (and, within one hook, the order it returned them). Each
is a map `{source, path, metadata, data?}` (`path` is relative to the output
directory; `data` is what the page's `render` result carried, if any: a
value of any shape, such as the page's entry in a search index). The host keeps a page's `data` with its
cached `render` result, so a page that is not rendered again still has
it. A renderer that wants a site-wide file declares an `assemble` hook.

### Ordering rules

Two hooks are **related** if one writes a data item the other reads or
writes (`any` overlaps everything), or a `before` / `after` names one
from the other. Unrelated hooks are not ordered: they may run at once,
though never two on one document (see Running the graph).

Related hooks are ordered by, in turn:

1. **Stage**: an earlier stage first.
2. **`before` / `after`**.
3. **Data flow**: a writer before a reader of the same item, when the
   flow goes one way only. When each writes something the other reads
   (two hooks that both rewrite `section`, say), this rule does not
   decide. Pairs whose one-way flow includes an export are ordered
   first, then the other pairs; each order also orders the pairs it
   implies, so an export's writer and reader are never put in the wrong
   order by a node or metadata flow that runs the other way through a
   third hook.
4. **Config order** of their plugins, then the plugin's own order of its
   hooks.

A rule only applies where the earlier rules leave the pair unordered.
These are startup errors, naming the hooks involved:

- a `before` / `after` that contradicts stage order (a `decorate` hook
  `before` a `structure` hook);
- a cycle among `before` / `after`;
- a hook that reads an export ordered before a hook that writes it (an
  export is only read once complete);
- an export declared as written both by document hooks and by a project
  hook, or by two project hooks (its shape would be ambiguous);
- a hook that writes `pages`, or reads it outside `assemble`.

Across stages a reader may come before a writer of a node kind or
metadata key; it then sees the tree as it was before the write.

The resulting order is fixed at startup, so it never depends on timing.

### Undeclared

A hook with no `reads` / `writes` reads and writes `any`: it is related
to every hook that reads or writes anything, so it runs after those of
earlier stages, before those of later ones, and one at a time with those
of its own stage, ordered by the usual rules. Slow, never mis-ordered.

A hook that writes `any` counts as the writer of an export it does not
read itself, if it is ordered before every hook that reads that export.
When no hook declares writing the export, a project hook among these
that returns it gives its whole value (the last such hook, if several
do); otherwise their document hooks' values make it, one per document.
This lets a plugin written for the 1.0-rc.1 passes declare each pass as
an undeclared hook: a transformer's results are exported as, say,
`<config name>.collected`, and the hooks that read that export wait for
the transformer's hooks.

### Running the graph

- **Per document, no barrier.** Each document walks the document hooks in
  graph order on its own. A document's next hook starts as soon as that
  document's previous related hook is done, whatever other documents are
  doing.
- **Project hooks are the barriers,** and only for what depends on them.
  A project hook runs once every hook writing what it reads is complete
  for every document. Only hooks related to it wait for it.
- **Exports.** A document hook that writes an export returns a value per
  document; the host merges them into a map from document source to
  value. A project hook that writes an export returns the whole value.
  An export is complete when every hook writing it is done.
- **Delivering exports.** Before a plugin's first hook that reads an
  export runs, the host sends it the export once, with the request
  `export`. The plugin keeps it for its hooks; hook requests do not
  carry export values.
- **Same document, unrelated hooks.** Two unrelated document hooks may
  run in either order on a document. The host runs one hook at a time on
  a document, and a later unrelated hook may pass an earlier one that is
  waiting for a project hook or an export. The output does not depend on
  this, as long as the declarations are accurate. Accuracy is the plugin
  author's responsibility. Related hooks always run in graph order.
- **Generated documents.** A project hook that writes `documents`
  returns new documents, each with a `source` path no other document
  has. They join the set and go through the document hooks the generating
  hook precedes, not every later hook; hooks that do not come after it
  never see them. A hook that wants generated documents declares reads
  `documents`. The host normalizes
  them and sets `generated: true` in their `metadata` (replacing any
  value the hook gave), so renderers can tell they have no source file.
  A generated document whose path is taken (or not a safe relative
  path) is an error.
- **Normalization.** Link targets are set again after a hook that writes
  `{"node": "link"}` (or `any`), not after every hook.
- **Missing references** are reported after the last hook before render.
- **Determinism.** Results and diagnostics are gathered in graph order,
  then source order.

For example, a navigation plugin declares three hooks: `nav/entries`
(document, `decorate`; reads `node:section` and `metadata:title`, writes
`export:nav-entries`), `nav/tree` (project; reads `export:nav-entries`,
writes `export:nav-tree`) and `nav/apply` (document; reads
`export:nav-tree`, writes `metadata:nav`). `nav/entries` runs on each
document as soon as that document is through the hooks before it;
`nav/tree` waits for every document's entry; `nav/apply` waits for
`nav/tree`. Hooks unrelated to the nav never wait for any of it.

### Requests

| Method | Params | Result |
|---|---|---|
| `hook/document` | `{hook, document}` | `{document?, metadata?, exports?, diagnostics, dependencies}` |
| `hook/project` | `{hook}` | `{exports?, documents?, files?, diagnostics, dependencies}` |
| `export` | `{name, value}` | nil |

- `hook/document` result: `document` when the hook writes a node kind (or
  `any`), the whole document as changed; otherwise `metadata`, a patch
  merged into the document's metadata, where a key set to `null` is
  removed. If a result has both, the host takes the document and then
  applies the metadata patch on top; `exports`, a map from export name to this document's value.
- `hook/project` result: `exports`, a map from export name to its whole
  value; `documents`, the generated ones; `files` only in `assemble`
  (output files). Files are merged with the renderer's first, then in
  config order; a path already taken is dropped with an error.
- `diagnostics` and `dependencies` are as in `parse`.
- The host does not check that a result stays within the hook's declared
  `writes`. Declarations are input to the scheduler; their accuracy is
  the plugin's responsibility.

## Document shape

The node kinds and their fields are in `schema/doctree/document.json`.
Whatever the source format, parsers produce the same shape, so any
hook or renderer works with any parser:

- Content under a title is wrapped in a `section` whose first child is the
  title `heading`; subsections nest inside it. The section's `id` is its
  anchor. A `heading` has an `id` only when it is not a section title.
- Parsers set only ids the author wrote. After parsing, the host gives
  every other section, and every heading that is not a section title, an
  id: the slug of its title text, made unique within the document.
  - Slug: lowercase the text; keep letters and digits (Unicode
    alphanumerics); replace each run of other characters with one `-`; drop
    `-` at either end. An empty slug becomes `section`.
  - Unique: ids the author wrote (on sections, headings, figures and
    anchors) are reserved first. A slug already taken gets `-1`, `-2`, ...
    appended, the first free one winning, in document order.
  - An id the author wrote twice in one document is a `duplicate-id`
    warning.
- The host also sets `target` on links without one whose `url` is a
  relative path to a parsed document (`target.document`, plus
  `target.anchor` from any `#fragment`) or a bare `#fragment`
  (`target.anchor` only). It does so again after each hook that writes
  links, so links a plugin adds without a `target` get one too.
- Common constructs have core kinds: `admonition`, `definition_list`
  (`definition_term` and `definition_description` children),
  `footnote_reference` / `footnote_definition`, `math`, `figure` (with an
  optional `caption` last), and `anchor` (an id with no content). Anything
  else is `custom` with a plugin-defined `kind`.
- A `link` to something in the project may carry a `target`: `document`
  (source path) and/or `anchor`, or an unresolved `label`. Renderers use the
  target, not the `url`, to build the output link.
- A `pending_reference` is a cross-reference by name (a role such as
  `py:func` or `ref`: its `domain`, `role` and `target`) that a plugin's
  `resolve` hook is expected to resolve, usually into a `link`.
  Its children are what to show; when `explicit` is false the author gave
  no title, and a resolver may replace them (an empty list shows the
  `target`). An `object_target` marks where a named object is defined
  (`domain`, `kind`, `name`, the anchor `id`), for resolvers and
  inventories to find. References left unresolved are reported after
  the hooks (see [Lifecycle](#lifecycle)).
- `span`s are byte offsets into the document's source text, `end`
  exclusive.

## Fragments

`parse` and `host/parse` may carry `fragment`: the text is a piece of a
document, not a whole file, and the result's `document.children` are the
nodes to insert where the text was (the document's `metadata` is not
read). `fragment.context` says which nodes:

- `"block"` (the default): block nodes. Headings make sections as in a
  document of their own, titled from level 1. The caller nests them
  under the section the fragment is inserted into, renumbering their
  titles so the highest is one level below that section's title (or 1 at
  the top level), the others at the same distance from it, none past 6.
- `"inline"`: inline nodes only. A parser that can only make blocks
  returns the children of the one paragraph it made.

The host does not normalize a fragment's ids or link targets; that
happens on the document it ends up in.

`origin` says where the text really comes from when that is not
`source`: `origin.source` names the file as a diagnostic's `source` does
(relative to the source directory, or absolute for a file outside it,
such as a doc comment's source file), and `origin.offset` is the text's
byte offset in it. The parser reports diagnostics about the text with
`origin.source` and spans shifted by `origin.offset`. Node spans stay
relative to the text; the caller, who knows where the text sits in its
own document, remaps them.

Directives and roles plugins defined apply to fragments as to
documents.

## Syntax extensions

Directives and roles (Sphinx's `versionadded`, `ref`, ...) are syntax:
only a parser can find them. Their meaning belongs to a plugin's hooks. A
plugin defines the ones it handles in its `defines` capability (see
[Definitions and overrides](#definitions-and-overrides)); the host merges
every plugin's definitions and sends the result to parsers in each
`parse` request's `syntax` field. A parser that supports syntax
extensions reads them with its format's syntax and makes the nodes below,
which the defining plugin's hooks handle. A parser that does not ignores
the field.

A directive declaration (`schema/protocol/initialize.result.json`):

| Field | Default | Meaning |
|---|---|---|
| `name` | | Lower case, e.g. `"versionadded"`. |
| `required_arguments`, `optional_arguments` | 0 | How many arguments it takes. |
| `final_argument_whitespace` | false | Whether the last argument takes the rest of the text, spaces included. |
| `argument` | `"text"` | `"inline"`: the argument is also parsed as inline markup. |
| `options` | `{}` | Option names: `"flag"` (no value), `"value"` (may be empty) or `"required"` (a value). |
| `content` | `"none"` | `"blocks"`: parsed as block markup; `"text"`: kept as written (code, a list of names). |

A role declaration has only a `name`. A name `<domain>:*` (e.g.
`"py:*"`) defines every role of that domain (`py:func`, `py:class`, ...)
that no plugin defines by name; a role defined by name wins over a
pattern. The node's `name` is then the role as written.

What parsers make:

- A directive is a `custom` node whose `kind` is its name, with the
  attributes `argument` (the arguments as one string, if any), `options`
  (a map from name to value: `true` for a flag, else the text) and, for
  text content, `content` (the text, without the trailing newline). Its
  children are its parsed content; for an inline argument, the first child
  is a `custom` node of kind `directive_argument` holding the parsed
  argument. Problems (an unknown option, a missing argument, content where
  none is allowed) are warnings; the reStructuredText parser reports them
  as docutils does.
- A role is a `custom` node of kind `role` with the attributes `name` and
  `text` (backslash escapes removed), and the text as its one `text`
  child, so plain-text views of it (titles, ids) are right.

The syntax per format: in reStructuredText, `.. name:: argument`, option
field lines and indented content, and `` :name:`text` ``. In Markdown,
MyST's: a fenced block whose info string starts with `{name}` (the rest is
the argument; leading `:name: value` lines or a `---` YAML block are
options; the rest is content), and `` {name}`text` ``.

A directive nobody defined stays a `custom` node of its name with
`argument`, `options` and `content` as text, for a hook to find.

Renderers draw a `custom` node they don't know as a container of its
children; a `custom` node with the attribute `inline: true` is inline
(`render-html` uses a `span`, or the element named by `html_tag`, with
`title` as its title). A block one may name its element with `html_tag`
too (`render-html` uses a `div` otherwise); a `pre` keeps its content's
spaces and newlines, and with an inline child naming `code` it is drawn
as code blocks are (preformatted text with markup in it, such as a
grammar).

### Definitions and overrides

`defines`, in the capabilities, holds what a plugin claims a name for:

| Field | Holds |
|---|---|
| `nodes` | Custom node kinds the plugin introduces: `{"name": "custom:mermaid", "override": true}`; `override` is optional. |
| `directives` | Directive declarations as above. |
| `roles` | Role declarations as above (`py:*` patterns included). |

A directive or role definition is its declaration map with an optional
`"override": true` beside the declaration's own fields, e.g.
`{"name": "note", "content": "blocks", "override": true}`. `override`
defaults to false and is omitted when false.

Core node kinds are defined by the document tree schema, as if by the
host.

- Two definitions of one name, neither an override: **startup error**
  naming both plugins.
- An override replaces the definition it shadows. Among several overrides
  of one name, the **last in config order wins**; the host logs the
  winner at `info`.
- The project can mark a definition as an override for a plugin that does
  not, to settle a clash between plugins it cannot edit, with `overrides`
  in the plugin's `[[plugins]]` entry (see
  [Running a plugin](#running-a-plugin)):

  ```toml
  [[plugins]]
  name = "my-admonitions"
  builtin = "..."
  overrides = [{ directive = "note" }, { node = "custom:admonition" }]
  ```

- A role defined by name wins over a `<domain>:*` pattern without being
  an override; two patterns for one domain are a clash.

## Diagnostics

Results and the `diagnostics` notification carry diagnostics: a
`severity`, a `message`, and optionally the `source` file, a `span` in it
and a short `code` (`"broken-link"`). Severities:

| Severity | Meaning |
|---|---|
| `error` | The build fails (after finishing, so every problem is reported). |
| `warning` | Probably a mistake; the build continues. |
| `info`, `hint` | Worth knowing. |

A request that fails outright answers with an error instead (below); the
build stops with that error.

## Errors

```
{"code": <i32>, "message": <string>, "data": <any, optional>}
```

| Code | Meaning |
|---|---|
| -32700 | The message could not be decoded. |
| -32600 | The message is not a valid request. |
| -32601 | No handler for the method. |
| -32602 | The params do not match the method's params type. |
| -32603 | The handler failed. |
| -32800 | The request was cancelled. |

## Cancellation

Either side may cancel a request it sent with the notification
`$/cancel` and params `{"id": <id>}`. The receiver stops work on it if it can
and answers the request with error -32800. A response may still arrive if the
work finished first; the canceller ignores it.

## Configuration

A plugin's settings are its own files, under the project's `.config/`
directory (next to the project config file), in any format; the host does
not interpret them (it only digests the files a plugin names, below), and
lays down nothing about what is inside `.config/`.
`initialize` gives the plugin `config`: `dir`, the absolute path of
`.config/` (whether or not it exists), and `name`, the plugin's name in
the project config, so two instances of a plugin can keep separate
settings (the recommended layout is `<vendor>/<name>/`; lsdocs' own
plugins read `lsdocs/<name>/settings.toml`). The plugin answers with
`config_files`: the files it read, relative to `.config/` or absolute,
including ones it looked for and did not find. The host digests them
into the plugin's cache keys, so changing one (or creating one) is a
change of settings, and `lsdocs serve` restarts the plugins when
anything under `.config/`, or one of these files, changes. A plugin
whose settings name other files it reads at startup (a theme
directory, say) may list those too, and directories, whose entries
being added or removed `lsdocs serve` also notices. A plugin that cannot read its
settings fails `initialize`.

## Caching

A plugin whose results depend only on the request, the project settings and
its name, version and settings files (`config_files`) may say so with `cache` in its capabilities:
a string covering any other input it reads (for example a digest of a
template file), or `""` if there is none. The host may then reuse an
earlier result for the same inputs instead of sending the request. A plugin
without `cache` is never cached. Diagnostics in a cached result are
reported again; notifications sent while producing it are not.

The cache key of a `hook/document` result covers the document, the
plugin's cache inputs above, and a digest of each export the hook reads.
A `hook/project` result's key covers the exports it reads.

Results of `parse`, `hook/document` and `hook/project` may list
`dependencies`: files they depend on besides the request (included files, the source code of generated pages),
as absolute paths or relative to the project directory. A cached result is
reused only while each is unchanged (one that was missing must still be
missing), and `lsdocs serve` rebuilds when one changes, even outside the
project directory.

## Example session

A parser plugin's session, with MessagePack values written as JSON (the
`initialize` params are shortened):

```
host -> [0, 0, "initialize", [{"protocol_version": "1.0-rc.2",
          "host": {"name": "lsdocs", "version": "0.1.0"},
          "project": {"root": "/home/me/docs", "files": ["index.txt"]},
          "config": {"dir": "/home/me/docs/.config", "name": "txt"}}]]
plugin -> [1, 0, null, {"protocol_version": "1.0-rc.2",
          "plugin": {"name": "parser-txt", "version": "1.0.0"},
          "capabilities": {"parse": {"extensions": ["txt"]}, "cache": ""}}]
host -> [2, "initialized", []]
host -> [0, 1, "parse", [{"source": "index.txt", "text": "Hello.\n"}]]
plugin -> [1, 1, null, {"document": {"source": "index.txt", "children": [
          {"type": "paragraph", "span": {"start": 0, "end": 6},
           "children": [{"type": "text", "value": "Hello."}]}]}}]
host -> [0, 2, "shutdown", []]
plugin -> [1, 2, null, null]
host -> [2, "exit", []]
```

The notification `initialized` is the 3-element array
`[2, "initialized", []]`, which is 15 bytes of MessagePack:

```
93 02 ab 69 6e 69 74 69 61 6c 69 7a 65 64 90
```

Framed, it is preceded by its length:

```
00 00 00 0f  93 02 ab 69 6e 69 74 69 61 6c 69 7a 65 64 90
```
