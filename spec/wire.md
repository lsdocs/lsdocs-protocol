# lsdocs wire protocol

Status: **protocol version `0.11.1`**, before 1.0: a minor version may
break, a patch version only adds (see [Versions](#versions)).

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
and what data it reads and writes. Plugins share data through
**collections**: named, shaped data that any hook may add entries to and
any hook may read. The host draws the build as a graph from those
declarations and schedules it. A plugin is a program that
answers requests for any of these; the host discovers files, runs the
build, and writes the output.

## Versions

The protocol version is a semver `MAJOR.MINOR.PATCH` (`0.11.1`). The host
and the plugin each state theirs in the handshake, so each knows the
other's; the host ends the session if they are not compatible, by the
caret rule:

- Before 1.0, two versions are compatible if their minor versions are
  equal (`0.8.0` and `0.8.3`; not `0.8.0` and `0.9.0`).
- From 1.0, two versions are compatible if their major versions are
  equal.

A peer may speak a newer patch than the other: it learns the other's
version at `initialize` and avoids what that version lacks, or ends the
session with an error naming both versions.

A patch version only adds things older peers can ignore:

- new optional fields (receivers ignore fields they do not know, and treat
  a missing optional field as absent);
- new optional capability fields, and new methods or notifications that are
  only sent to a peer that announced support for them;
- new diagnostic codes, new log levels' meanings within the existing set;
- new [generic types](#generic-types) for shapes (a host that does not
  know a type in a declared shape ends the session at `initialize` with
  an error naming it).

These need a new minor version before 1.0, and a new major version
after: removing or renaming a method or field,
changing a field's type or meaning, making an optional field required,
and adding a node kind to the document tree (older plugins would fail to
decode it; plugin-specific content uses `custom` nodes instead).

`0.11.0` added builds of several formats. `formats` of the `render`
capability is a list of maps, `format` in the `render` params a map, and
the hook and `collection` params have a `format` too. A hook declaration
may have `formats`, and its `reads` the data item `{"format": {}}` (see
[Formats](#formats)). It also added the requests `draw` and `host/render`
with `draws` of a node definition and `drawn` of `initialized` (see
[Drawing nodes](#drawing-nodes)), `dependencies` of a `render` result, and
`index` hooks that read `files`. `0.11.1` added `each` of a command (see
[Commands](#commands)). An older host ignores it: a command that two
plugins offer is then an error, as before.

`0.10.0` added spans in other files: `sources` of a document and `source`
of a span (see [Spans](#spans)). A plugin that ignored them would take a
place in one file for a place in another. `0.10.1` added `children` of a
`code_block` and `optional` of a `pending_reference` (see
[Document shape](#document-shape)). A document that passes through an
older plugin or host may lose both: code is then without its links, and a
reference outside of code is reported if nothing resolves it. An older
plugin that keeps fields it does not know may change `value` alone, and
the block then shows the code as it was. `0.10.2` added `collapsible` of an
`admonition`. A document that passes through an older plugin or host may
lose it: the admonition then does not fold.

`0.9.0` replaced `origin.lines` with `origin.spans` (see
[Fragments](#fragments)), which can map a placeholder within a line.
`0.9.1` added `fragment.dialect_preset`.

`0.8.0` replaced the release-candidate versions (`1.0-rc.N`, each
compatible only with itself) with semver versions and the caret rule;
added plugin commands (the `commands` capability and the `command`
request; see [Commands](#commands)); and removed the `runtime`,
`module` and `entry` keys of `[[plugins]]` entries (a Python or Node.js
plugin is a `command`).

`1.0-rc.7` added optional descriptions to directive, role and option
declarations (see [Syntax extensions](#syntax-extensions)).

`1.0-rc.6` added output prefixes: the `output_prefix` capability, `site`
and `output_prefix` in the `initialized` params, and `base: "outside"`
on `files` entries (see [Output prefixes](#output-prefixes)); and
`output_dir` and `versioning` (a version request) in the project info
of `initialize`.

`1.0-rc.5` added the `generate` stage and the hook `priority`, which
orders the hooks of a stage in place of data flow; it removed `before`
and `after`, and `{"documents": {}}` in `reads`.

`1.0-rc.4` renamed the stages (`structure`, `resolve`, `decorate` and
`assemble` became `draft`, `edit`, `layout` and `index`), added `audit`,
and made every stage a barrier: stage order now applies to every pair
of hooks.

`1.0-rc.3` replaced exports, the `pages` export, render `data` and
`assemble` files with collections; added the `directive` and `role`
node kinds and data items, parser built-ins, the stash and `initialized`
params; made hook `reads` and `writes` required; and removed the `any`
data item.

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

A plugin in any language is a `command`: a Python or Node.js plugin is
started however its author or user likes, e.g. `["uv", "run",
"my-plugin"]`, `["uvx", "lsdocs-parser-rst", "run-plugin"]` or `["npx",
"my-plugin"]`. First-party plugins use `builtin = "<name>"` in place of
`command` and run inside the host.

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
- Binary data (render output, file bytes) is MessagePack `bin`.
- MessagePack extension types are not used.

## Methods

Params and results are in `schema/protocol/<name>.params.json` and
`<name>.result.json`, where `<name>` is the method with `/` replaced by `.`
(`hook/document` is `hook.document`).

| Method | Kind | Direction | Params | Result |
|---|---|---|---|---|
| `initialize` | request | host -> plugin | `initialize.params` | `initialize.result` |
| `initialized` | notification | host -> plugin | `initialized.params` | |
| `parse` | request | host -> plugin | `parse.params` | `parse.result` |
| `hook/document` | request | host -> plugin | `hook.document.params` | `hook.document.result` |
| `hook/project` | request | host -> plugin | `hook.project.params` | `hook.project.result` |
| `collection` | request | host -> plugin | `collection.params` | nil |
| `render` | request | host -> plugin | `render.params` | `render.result` |
| `host/parse` | request | plugin -> host | `host.parse.params` | `host.parse.result` |
| `draw` | request | host -> plugin | `draw.params` | `draw.result` |
| `host/render` | request | plugin -> host | `host.render.params` | `host.render.result` |
| `command` | request | host -> plugin | `command.params` | `command.result` |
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
| `parse` | `extensions`, `builtins` | File extensions (without the dot) the plugin parses. The first parser in config order that takes a file's extension (and whose `files` globs match) parses it. Files no parser takes are copied to the output. `builtins`: the directives and roles its format builds in; see [Definitions and overrides](#definitions-and-overrides). |
| `render` | `formats`, `reads`, `writes` | The output formats the plugin renders; see [Formats](#formats). `reads` and `writes`: the collections it reads (complete before it renders) and writes entries to; collection items only. |
| `hooks` | | The hooks the plugin runs; see [Hooks](#hooks). |
| `max_concurrency` | | Most requests it handles at once. |
| `cache` | | See [Caching](#caching). |
| `defines` | `nodes`, `directives`, `roles` | Node kinds, directives and roles the plugin defines; see [Definitions and overrides](#definitions-and-overrides). |
| `commands` | `name`, `summary`, `each` | The command-line tools the plugin offers; see [Commands](#commands). |

## Lifecycle

1. Host -> plugin request `initialize`, with the host's protocol version,
   the project (its name and version, its directory, the source
   directory, the output directory, every source file, and any version
   request),
   the site (title, base URL), `config` (see
   [Configuration](#configuration)) and `stash`, the plugin's stash
   directory (see [Files and the stash](#files-and-the-stash)). The
   plugin answers with its protocol version, name, version, capabilities
   and the `config_files` it read its settings from. The host ends the connection if the versions are not
   compatible.
2. Host -> plugin notification `initialized`, with `unread`: the
   collections the plugin writes that no configured plugin reads (see
   [Writes nobody reads](#writes-nobody-reads)); and, when a plugin
   declared an output prefix, `site` and `output_prefix` (see
   [Output prefixes](#output-prefixes)). A renderer also gets `drawn`
   (see [Drawing nodes](#drawing-nodes)).
3. The build, in this order:

   1. `parse` for each file the plugin parses: its path (relative to the
      source directory, `/` separators), its text, and the `syntax` every
      plugin defined. The result is the document and any diagnostics.
   2. The host then normalizes every document (see
      [Document shape](#document-shape)).
   3. The hooks of the stages `generate`, `draft`, `edit` and `layout`, in
      the order of the build graph and as it allows in parallel, by
      `hook/document` and `hook/project` (see [Hooks](#hooks) and
      [Running the graph](#running-the-graph)). Ids and link targets
      are set again after a hook that writes sections or links.
   4. Every `pending_reference` still in a document is replaced by its
      children (or by its `target` text when it has none), with a
      `missing-reference` warning unless it is `optional`. Then every
      `directive` and `role` node still in a document is replaced by its
      children (kept as it is when it has none), with an `unhandled-directive` or
      `unhandled-role` warning.
   5. `render` for each document, by the first plugin (in config order)
      that renders the format. Its result may carry entries for the
      collections the renderer writes.
   6. The host writes the `pages` collection, then runs the `index`
      hooks, which read it: project files that point into every rendered
      page, such as a sitemap. Then it runs the `audit` hooks.
   7. The host writes every entry of the `files` collection to the
      output (see [Files and the stash](#files-and-the-stash)), under
      the output prefix if there is one.

   Steps 3 to 7 are made for each format of the build (see
   [Formats](#formats)).

   The plugin may send `log`, `progress` and `diagnostics` notifications at
   any time. While it handles `parse`, `hook/document`, `hook/project` or
   `render` it may send `host/parse` requests: the host parses the text with the parser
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

## Formats

A build makes the formats its command names, or else `html`. A plugin
declares those it renders in `formats` of its `render` capability:

| Field | Required | Meaning |
|---|---|---|
| `name` | yes | The format's name, as the command takes it: `"pdf"`. Lowercase letters, digits and `-`, starting with a letter (`[a-z][a-z0-9-]*`); a host refuses any other at `initialize`. |
| `markup` | no | What its text is written in: `"typst"`. Omitted: the name. |
| `separate` | no | `true`: its files go to a directory of their own beside the output directory, `<output_dir>-<name>`. |
| `pages` | no | `false`: documents do not become files each (a book). Only the entries, diagnostics and dependencies of a `render` result are used then (it may omit `output` and `extension`), the collection `pages` is empty, and of the collection `files` only the renderer's own entries are written. |

A request names the format it is for as `format`, a map of `name` and
`markup`.

Several formats are made at once. Each goes through the hooks, `render`,
`index` and `audit` on its own, in one session, and a plugin is sent the
requests of all of them in any order:

- A hook with `formats` runs only for those, by name.
- Collections are a format's own: a plugin keeps what `collection` brings
  by format and name, and a hook reads those of the format of its request.
- The host may use a hook's result for every format in which its input is
  the same. A hook whose result depends on the format says so with
  `{"format": {}}` in its `reads`. Without it, the `format` of a request is
  only for finding collections.
- `max_concurrency` is for all formats together.
- A plugin has one [stash](#files-and-the-stash) for all formats. A file in
  it whose content depends on the format, or on anything else a cached
  result may differ in, needs a name of its own, such as one with a digest
  of its content: another format may write the same path at the same time,
  and a later build may reuse an earlier result that names it.

## Hooks

A hook is declared in the `hooks` capability of the `initialize` result.
Each hook has:

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Unique within the plugin, e.g. `"toc"`. Diagnostics name it `<plugin name>/<id>`; requests name the hook by `id` alone. |
| `scope` | yes | `"document"`: called once per document. `"project"`: called once, after everything it reads is complete. A host that does not know a scope ends the session at `initialize`. |
| `stage` | yes | One of the stages below. |
| `priority` | no | An integer from 0 to 999, default 500: its order within its stage, lower first (see [Ordering](#ordering)). |
| `reads` | yes | Data items; `[]` for none. |
| `formats` | no | The names of the formats the hook runs for; omitted: all (see [Formats](#formats)). |
| `writes` | yes | Data items; `[]` for none. Names every node kind, directive, role, metadata key and collection the hook changes **or produces**. |

### Data

A data item is a one-key map:

| Item | Wire | Example |
|---|---|---|
| Node kind | `{"node": "<kind>"}` | `{"node": "section"}`, `{"node": "custom:mermaid"}`, `{"node": "*"}` |
| Directive | `{"directive": "<name>"}` | `{"directive": "note"}` |
| Role | `{"role": "<name>"}` | `{"role": "py:func"}`, `{"role": "py:*"}` |
| Metadata key | `{"metadata": "<key>"}` | `{"metadata": "toc"}` |
| Collection | `{"collection": {"name": "<name>", "shape": <shape>}}` | `{"collection": {"name": "html-assets", "shape": {"record": {"path": "output-path", "kind": {"enum": ["css", "js"]}}}}}` |
| Document set | `{"documents": {}}` | written by a hook that generates documents; never read |
| Format | `{"format": {}}` | read by a hook whose result depends on the format (see [Formats](#formats)); never written |

Node kinds are named as in the document tree (`"heading"`,
`"custom:<kind>"`). A directive item names `directive` nodes of that
name, a role item `role` nodes of that name; `{"role": "<domain>:*"}`
names every role of a domain. Node kinds, directives and roles are
matched by **kind**: the node's `type`, `custom:<kind>`,
`directive:<name>` or `role:<name>`, so the directive `note`, the role
`note` and the node kind `custom:note` never collide.

`*` is reserved in node items: `{"node": "*"}` names every known
document-tree node, that is every core kind, every defined custom kind,
and `directive` and `role` nodes of any name. It is for hooks that
expand their own placeholders into content of any kind, such as a parsed
doc comment, which can hold other plugins' directives and roles. It
covers no key of a document's `metadata` map, no collection and not the
document set; a hook that also writes those names them.
`*` alone is not a role name.

Which documents a document hook is sent: those containing a node that
a node, directive or role item in its `reads` names (as the document is
when the hook's turn comes), or every document if its `reads` names
none. `{"node": "*"}` does not narrow the documents a hook is sent.
`reads` filters and keys the cache; it does not order hooks (see
[Ordering](#ordering)).

Collections are described under [Collections](#collections).

### Stages

In order:

| Stage | Before render | For |
|---|---|---|
| `generate` | yes | Bring pages into being: from settings, environment conditions, files, or the source pages (scan them, then build pages from what they hold). |
| `draft` | yes | Bring in content: expand placeholders, sections, toctrees, numbering. |
| `edit` | yes | Check references and turn them into links; collect and use inventories. |
| `layout` | yes | Presentation on the final tree: toc, nav, highlighting. |
| `index` | no, after render | Project files that point into every rendered page: a sitemap, a search index, a feed. Like a book's index, compiled last from the finished pages; not to be confused with a plugin's own index collections. |
| `audit` | no, after `index` | Checks on what goes out: warnings, stats, a report. |

Every stage is a barrier. A hook of a stage runs only after every hook
of every earlier stage has finished, on every document. A stage's name
says what work belongs in it; it does not limit what a hook may write.

Generate pages in `generate`. Its document hooks see the pages that
exist when they run: the source pages, and the pages generated at a lower
priority in `generate`. Every hook from `draft` on sees every page
generated there.

A project hook of a later stage before render may still generate
**late pages**, such as a glossary or general index built from
everything. A late page goes through only the document hooks after its
generator in its stage (in [Ordering](#ordering)), and every hook of the
later stages.

`index` and `audit` hooks have `project` scope only. They read the `pages`
collection, which the host writes after render: one entry per rendered
page, the parsed documents in their existing order, then the generated
ones, in the order of the hooks that generated them (and, within one
hook, the order it returned them). Its shape is `{"record": {"source":
"source", "path": "output-path", "metadata": {"map": "any"}}}` (`path`
is relative to the output directory). A renderer that wants per-page
data for a site-wide file writes its own collection from `render` (a
search index's record for the page, say), and an `index` hook reads
it.

`index` stays the stage for project files made from every rendered
page; it is not the only place files come from (see
[Files and the stash](#files-and-the-stash)).

### Ordering

Hooks are ordered by, in turn:

1. **Stage**: an earlier stage first (see [Stages](#stages)).
2. **Priority** within a stage: lower first.
3. **Config order** of their plugins.
4. The plugin's own **order of its hooks**.

Data flow does not order hooks: `reads` and `writes` decide which
documents a hook is sent, its cache key, which collections it is sent
and when a project hook may run (see [Running the graph](#running-the-graph)),
never which of two hooks comes first. The order is fixed at startup, so
it never depends on timing.

Named priorities, as the SDKs spell them; the wire carries the number:

| Name | Priority |
|---|---|
| `first` | 100 |
| `early` | 300 |
| `normal` | 500 |
| `late` | 700 |
| `last` | 900 |

Conventions by stage:

| Stage | `early` | `normal` | `late` and after |
|---|---|---|---|
| `generate` | inputs a generator needs (scanning the source pages) | generators | |
| `draft` | | expanding placeholders | hooks that read what the expansions produced: collectors of what pages hold, then late pages made from it |
| `edit` | rewriting content (roles and directives into nodes) | | reading final text (titles, headings, inventories), then resolving references against what was collected |
| `layout` | | presentation | |

These are startup errors, naming the hooks involved:

- a priority above 999;
- a hook that reads `{"documents": {}}`;
- a hook that reads a collection ordered before a hook that writes it (a
  collection is only read once complete). In one stage, a reader at the
  same priority as a writer of another configured plugin (another
  instance of the same plugin counts) is an error too; within
  one plugin, its order of hooks decides;
- a renderer that reads a collection an `index` or `audit` hook writes;
- a hook or renderer that writes `pages`, a hook that reads it outside
  `index` or `audit`, or one that reads `files` outside `index`;
- a writer's shape that does not provide a reader's (see
  [Shapes](#shapes)).

A reader may come before a writer of a node kind or metadata key; it
then sees the document as it was before the write.

### Collections

A **collection** is named data with a declared shape that any hook (and
any renderer) may write entries to and any may read. Collection names
are non-empty, made of ASCII letters, digits, `-`, `_` and `.`, and
global to the project. `pages` and `files` are the host's (below).

- **Entries.** A hook or render result carries `entries`: a map from
  collection name to a list of entries. Document hooks and project hooks
  may both write to one collection. The host wraps each entry as
  `{from, source?, value}`: `from` is the writing plugin's name (as in
  its `initialize` result), `source` the document a document hook or a
  render was called on. A plugin cannot set either.
- **Order.** A collection's entries are ordered by the graph order of
  their writing hooks (renderers after every hook before render), then
  document source order, then their order in the result. Its value never
  depends on timing.
- **Completeness.** A collection is complete when every hook writing it
  is done (and, for one a renderer writes, every page is rendered).
- **Delivery.** Before a plugin's first hook (or render) that reads a
  collection runs, the host sends it once, with the request `collection`
  (`{name, entries, format}`), each entry reduced to the reader's shape (see
  [Shapes](#shapes)). The plugin keeps it for its hooks; hook requests
  do not carry collections. A collection nobody writes is sent as `[]`.
- **Host collections.** The host writes `pages` (see
  [Stages](#stages)) and reads `files` (see
  [Files and the stash](#files-and-the-stash)). No hook writes `pages`,
  and `files` always counts as read. An `index` hook that reads `files` gets
  the entries that hooks before render and the renderer's `render` results
  wrote: a book finds there the images that plugins bring. It does not wait for other `index` hooks that write
  to `files`, and may write to it itself.
- **Renderers** read collections complete before they render.
- **Caching.** A hook's cache key covers a digest of each collection it
  reads (see [Caching](#caching)).

#### Shapes

Every collection item in `reads` or `writes` carries a `shape`, built
from the [generic types](#generic-types). A reader's shape is what it
requires; a writer's is what it provides. At startup, for each reader
and each writer of a collection, the host checks that the writer's shape
provides the reader's:

- every field the reader requires is in the writer's shape, with a
  compatible type: equal, an `integer` for a `float`, or for an `enum` a
  subset of the reader's values; `list`, `map` and `record` compare
  element-wise;
- a field the reader marks optional may be missing from the writer;
- a field the writer marks optional is not compatible with one the
  reader requires;
- a reader's `any` accepts any writer type; a writer's `any` provides
  only a reader's `any`.

A mismatch is a startup error naming both plugins and the field. Writers
need not match each other. Before delivery, the host drops the record
fields a reader's shape does not name, at every level, so each reader
gets exactly its shape: render-html can read `{path, kind}` from
`html-assets` while a writer also sends `order` for another reader.

The host checks each entry a hook writes against that hook's declared
shape; an entry that does not fit is dropped with a warning naming the
hook (code `entry-shape`).

No shared code is needed: each plugin declares its own type, and the
host compares structure. `lsdocs shapes` prints every configured
plugin's collections, readers, writers and shapes.

#### Writes nobody reads

- **At startup**, the host warns once for each collection that has
  writers but no reader: "icons writes `html-assets`, which no
  configured plugin reads; its entries are dropped". Those entries are
  then dropped without further warnings.
- **The host tells each plugin what goes unread**: the collections it
  writes that no hook or renderer of any configured plugin reads, whatever
  formats the build makes, in the `unread` field of the `initialized`
  notification, so it can skip that work: an icon plugin with only a PDF renderer
  configured builds no CSS. One that is read in a format this build does not
  make is not listed, since a result may be reused in a build that does.
- **An entry for a collection the hook did not declare** in `writes` is
  dropped with a warning naming the hook (code `undeclared-entry`).
- A reader of a collection nobody writes gets an empty list, with no
  warning: optional inputs are normal.

### Generic types

The protocol defines the types shapes are built from, not collections. A
shape is a string naming a type, or a one-key map:

| Type | Wire | Meaning, and what the host does with it |
|---|---|---|
| scalars | `"string"`, `"integer"`, `"float"`, `"boolean"` | A `float` value may be an integer. |
| `any` | `"any"` | Any value. The host checks nothing inside it. For data the user defines, such as a page's front matter (`{"map": "any"}`), not as a way around typing. |
| list | `{"list": <shape>}` | |
| map | `{"map": <shape>}` | String keys. |
| record | `{"record": {"<field>": <shape>, ...}}` | Fields; `{"optional": <shape>}` marks one optional, which a value may leave out or set to `nil`. A value may have fields its shape does not name. |
| enum | `{"enum": ["css", "js"]}` | One of these strings. |
| `file` | `"file"` | `{"stash": "<path>"}`, a file in the writer's stash, or `{"bytes": <bin>}`. The host digests it for the cache keys of the hooks that read it. |
| `output-path` | `"output-path"` | A safe relative path in the output: `/`-separated, with no empty, `.` or `..` segment, no `\` and no `:`. |
| `source` | `"source"` | A document's source path. |
| `target` | `"target"` | Where a link goes, as a `link`'s `target`: `document` and/or `anchor`, a `label`, or an external `url`. Each renderer turns it into its own link. |
| `inline`, `blocks` | `"inline"`, `"blocks"` | Document-tree content: a list of nodes, such as a title with markup. |

### Files and the stash

The host reads the collection `files`, of shape `{"record": {"path":
"output-path", "content": "file", "base": {"optional": {"enum":
["outside"]}}}}` (`base`: see [Output prefixes](#output-prefixes)). Any hook in any stage, or a
renderer, may write to it. At the end of the build the host writes every
entry to the output. Two entries for one path, or an entry for a path a
page or a copied file takes, is an error naming both writers (code
`output-path-clash`), and the build fails.

Each plugin has a **stash**: a directory of its own for files it makes
during the build, its absolute path sent in `initialize` (`stash`). The
host keeps it between builds, under its build cache
(`.lsdocs-cache/stash/<plugin>/`), so a cached result that names a file
in it still finds the file; a clean build empties it. A plugin writes
only to its own stash. A `file` value a plugin writes is
`{"stash": "<path>"}`, relative to its stash with `/` separators, or
`{"bytes": <bin>}`. In what a reader gets, the host makes a stash path
absolute, so a plugin may read any `file` it is given.

For example, inline icons, end to end: a plugin defining the role `ii`
reads `{"role": "ii"}` in a `draft` hook (before those that collect
titles, which would have the icon's name in them), replaces each role
with a `custom:icon` node and writes an entry with the icon's SVG to a
collection `icons`; its `layout` project hook reads `icons`, writes one
CSS file with each icon once to its stash, and writes `files`
(`_assets/icons.1a2b3c4d.css`, named after its content, so that a
browser's cached copy is never out of date) and `html-assets`
(`{path: "_assets/icons.1a2b3c4d.css", kind: "css"}`); render-html reads
`html-assets` and links the file from every page. Every step is
declared, so the graph orders all of it, and none of it waits on
`index`.

### Output prefixes

A plugin may write the whole build under a folder of the output: its
capabilities carry `output_prefix`, an `output-path` (a version, say,
`"2.1"`). A prefix that is not a safe output path ends the session at
`initialize`, naming the plugin.

- **Joining.** The prefixes of every plugin that declares one are joined
  with `/` in config order, the first outermost: a language plugin
  (`"fr"`) listed before a versioning plugin (`"2.1"`) gives `fr/2.1`.
- **Writing.** The host writes every page, every copied file and every
  `files` entry under the joined prefix. `pages` paths, and paths in
  `files` entries, stay relative to that folder (the build root).
- **The site.** `initialized` carries `site`: the `initialize` site with
  `base_url` ending in the whole prefix and `/` (an unset `base_url`
  stays unset), and `output_prefix`, the joined prefix. A plugin that
  uses `base_url` (a sitemap, canonical links) uses this one; the
  `initialize` one is the site root's. Without any prefix, neither field
  is sent.
- **Outside.** A `files` entry with `base: "outside"` is written in the
  folder the writing plugin's own prefix segment sits in: for a
  versioning plugin with the prefix above, `fr/`; for the outermost
  plugin, the output directory. This is where a list of versions or an
  alias folder goes. An `outside` entry from a plugin with no prefix of
  its own is dropped with an error diagnostic (code
  `outside-without-prefix`).
- **Clashes** are checked on the paths as written, `outside` ones
  included (code `output-path-clash`).
- **Version requests.** `lsdocs build version` sends `project.version`
  and `project.versioning` (`{aliases?, default?, title?}`, only what the
  command line gave) to every plugin, for whichever plugin builds
  versions. With a version request, the host fails the build at startup
  when no plugin declared a prefix segment equal to `project.version`.

`project.output_dir` in `initialize` is the absolute output directory,
without any prefix, so a plugin can read what earlier builds left there.

### Running the graph

- **Per document, in order.** Each document walks the document hooks
  of a stage in [order](#ordering), one at a time: a document's next
  hook starts as soon as its previous one is done, whatever other
  documents are doing.
- **Project hooks** run once every hook before them that writes what
  they read is done on every document (and every collection they read is
  complete). A document hook after a project hook waits for it only if
  it reads what the project hook writes, or the project hook writes
  `documents` (every later document hook of a generator's stage waits
  for it); otherwise it may pass it.
- **Collections.** A collection is complete, and is delivered, as
  described under [Collections](#collections).
- **Stages.** A stage's document hooks start on a document once every
  document is done with every earlier stage (see [Stages](#stages)).
- **Generated documents.** A project hook that writes `documents`
  returns new documents, each with a `source` path no other document
  has. They join the set and go through the document hooks after the
  generating hook, and every later stage. The host normalizes
  them and sets `generated: true` in their `metadata` (replacing any
  value the hook gave), so renderers can tell they have no source file.
  A generated document whose path is taken (or not a safe relative
  path) is an error.
- **Normalization.** Link targets are set again after a hook that writes
  `{"node": "link"}` (or `{"node": "*"}`), not after every hook. So are
  ids, after one that writes `{"node": "section"}` or
  `{"node": "heading"}` (or `{"node": "*"}`).
- **Missing references** (but `optional` ones) and unhandled `directive`
  and `role` nodes are reported after the last hook before render.
- **Determinism.** Results and diagnostics are gathered in graph order,
  then source order.

For example, a navigation plugin declares three hooks: `nav/entries`
(document, `layout`, priority 500; reads `node:section` and
`metadata:title`, writes the collection `nav-entries`), `nav/tree`
(project, priority 600; reads `nav-entries`, writes `nav-tree`) and
`nav/apply` (document, priority 700; reads `nav-tree`, writes
`metadata:nav`). `nav/entries` runs on each
document as soon as that document is through the hooks before it;
`nav/tree` waits for every document's entry; `nav/apply` waits for
`nav/tree`. Project hooks that read nothing the nav writes never wait
for `nav/tree`, and document hooks that read nothing it writes may pass it.

### Requests

| Method | Params | Result |
|---|---|---|
| `hook/document` | `{hook, document, format}` | `{document?, metadata?, entries?, diagnostics, dependencies}` |
| `hook/project` | `{hook, format}` | `{entries?, documents?, diagnostics, dependencies}` |
| `collection` | `{name, entries: [{from, source?, value}], format}` | nil |

- `hook/document` result: `document` when the hook writes a node kind,
  directive or role, the whole document as changed; otherwise
  `metadata`, a patch merged into the document's metadata, where a key
  set to `null` is removed. If a result has both, the host takes the
  document and then applies the metadata patch on top.
- `entries` (both): a map from collection name to the entries this call
  adds.
- `hook/project` result: `documents`, the generated ones.
- `diagnostics` and `dependencies` are as in `parse`.
- Any hook may change any node, core kinds included, if it declares it.
  The host does not check that a document or metadata change stays
  within the hook's declared `writes`: declarations are input to the
  scheduler, and their accuracy is the plugin's responsibility. Entries
  are checked (see [Writes nobody reads](#writes-nobody-reads)).

## Drawing nodes

A plugin that introduces a node kind may also say how it looks. It lists
the markups it draws the kind in as `draws` of the definition in
`defines.nodes`. An override that replaces the definition replaces who
draws it. A kind in no definition, or in one without the markup of the
format, is drawn by nobody; renderers show its children.

1. The host tells a renderer with `initialized` which kinds are drawn, as
   `drawn`: a map from each markup it renders to a list of kinds.
2. While it renders a document, the renderer sends `host/render`
   (`{format, source, nodes, keep}`) with the nodes of those kinds that it
   does not draw itself: the outermost ones, in document order, all in one
   request. `keep` names the kinds that it does draw itself.
3. The host sends each plugin those of its kinds, in order, in one `draw`
   request (`{format, source, nodes}`). The result has `drawn`, with for each node
   the list of nodes that stand for it, or nil if the plugin does not draw
   this one. In the list, `raw` nodes in the format's markup are what the
   plugin draws. Nodes around or between them, usually the children of the
   node, are left for the renderer.
4. If there are nodes in the answers that plugins draw and the renderer does
   not keep, children included, the host has them drawn in the same way, and
   puts the results in their place, until none is left. It does not ask
   again for a node a plugin did not draw, only for those within it. After 32
   rounds, or when the answers hold more than 100000 nodes to draw, it fails
   the request, naming a kind that is left.
5. The renderer gets the answer to `host/render` in the same shape as that
   of `draw`, with the node itself where no plugin drew it, and draws the
   nodes in it. It adds the `diagnostics` and `dependencies` of the answer
   to those of its `render` result: the host does not, and without the
   dependencies a cached page would not be made again when a file that a
   drawing read changes.

Only a renderer sends `host/render`, and only while it handles `render`. A
plugin that handles `draw` sends neither `host/render` nor `host/parse`: it
would wait for a request that may be waiting for it.

`host/render` is answered with an error if a `draw` request fails, if its
result has another number of items in `drawn` than the request has nodes, if
drawings bring in nodes without end, or if the build does not make the
format. The renderer then fails the `render` request with that error.

The `source` of a span in the nodes, as of one in a diagnostic of a `draw`
result, counts in the `sources` of the document being rendered. `draw` does
not carry those: a plugin passes spans on as they are.

`files` of a result are files that its nodes name, such as the image of an
`image` node, as entries of the collection `files` are. The renderer puts
them where its format needs them. The host gives it stash paths as absolute
ones, as in a collection.

A plugin never asks for its node's children to be drawn, so drawing does not
wait for another plugin's work. `draw` requests do not count with the others
for `max_concurrency`, as a plugin that renders and draws gets them while it
waits for `host/render`. At most as many of them are in flight on their
own.

## Commands

A plugin may offer command-line tools of its own, run as `lsdocs <name>
[args...]`: everything after `<name>` is the command's, untouched. It
lists them in the `commands` capability, each with a `name`
(`[a-z][a-z0-9-]*`) and a `summary` (one line of plain text).

More than one plugin may offer a command of the same name if each of them
sets `each` of it to `true`; else the name is an error. The host then runs
the command for each of them, one after another in the order of the
project's config, with the same arguments. It goes on after one that
fails, and exits with the first exit code that is not 0. A plugin that
fails without an exit code counts as 1. If the user interrupts a command,
the host runs it for no more of them. `each` is for a command about the
plugin's own part of a project, such as the fonts of its output.

The host runs a command in a session of its own, over the `pipe`
transport only (a plugin that declares commands must support `pipe`),
so the plugin's stdin, stdout and stderr stay the user's terminal and
the plugin may use all three while the command runs. After
`initialized`, the host sends one `command` request and nothing else:

| Method | Params | Result |
|---|---|---|
| `command` | `{name, args, cwd}` | `{exit_code}` |

`args` are the arguments after the command's name; `cwd` is the user's
working directory, absolute (the plugin's own working directory is
still the project directory). The result's `exit_code` is the
command's, and the host exits with it (for several plugins, see above). A name the plugin does not offer
is error -32602. The host then sends `shutdown` and `exit`.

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
  - The host gives ids again after each hook that writes sections or
    headings, for those without an id. Ids already given do not change:
    one the hook brought that the document already has is a `duplicate-id`
    warning too.
- The host also sets `target` on links without one whose `url` is a
  relative path to a parsed document (`target.document`, plus
  `target.anchor` from any `#fragment`) or a bare `#fragment`
  (`target.anchor` only). It does so again after each hook that writes
  links, so links a plugin adds without a `target` get one too.
- Common constructs have core kinds: `admonition` (one that a reader can
  fold has `collapsible`, how it starts: `"open"` or `"closed"`; a renderer
  that cannot fold shows its content), `definition_list`
  (`definition_term` and `definition_description` children),
  `footnote_reference` / `footnote_definition`, `math`, `figure` (with an
  optional `caption` last), and `anchor` (an id with no content).
  Directives and roles in the source are `directive` and `role` nodes
  (see [Syntax extensions](#syntax-extensions)). Anything else is
  `custom` with a plugin-defined `kind`; `custom` is only for nodes
  plugins make.
- A `link` to something may carry a `target`: `document` (source path)
  and/or `anchor`, an unresolved `label`, or an external `url`. Renderers use the
  target, not the `url`, to build the output link.
- A `pending_reference` is a cross-reference by name (a role such as
  `py:func` or `ref`: its `domain`, `role` and `target`) that a plugin's
  `edit` hook is expected to resolve, usually into a `link`.
  Its children are what to show; when `explicit` is false the author gave
  no title, and a resolver may replace them (an empty list shows the
  `target`). One that is `optional` may well have no target, such as a
  type in a signature that nothing documents, and nobody reports it. An
  `object_target` marks where a named object is defined (`domain`, `kind`, `name`, the anchor `id`), for resolvers and
  inventories to find. Other references left unresolved are reported after
  the hooks (see [Lifecycle](#lifecycle)). A role's definer turns its
  role into a `pending_reference`; a resolver plugin (lsdocs'
  transform-links) resolves them against the link targets other plugins
  give it in a collection.
- A `code_block` with more than text in its code, such as links, has
  `children`: the code again, as inline nodes. `value` is there with them,
  for a plugin that wants only the code.
  - The text of the children (the `value` of every `text` and
    `inline_code` in them, at any depth, in order) is exactly `value`. A
    line break in the code is a newline in a `text`, not a `line_break`
    node. To keep it so, whoever makes a `pending_reference` in code gives
    it children and sets `explicit`; without, the reference may get other
    text when it is resolved.
  - A plugin that changes `value` changes the children too, or removes
    them. One that changes text in general leaves the children alone, as
    it does `value`.
  - A hook that highlights code keeps the `code_block`, children included,
    in what it makes: references may be unresolved then, and the renderer
    adds the links.
  - A renderer puts the links, other markup and anchors of the children
    into the highlighted code if the texts are the same, and else shows
    the children. One that does not know the children shows `value`.
- `span`s say where a node is written (see [Spans](#spans)).

### Spans

A `span` is `{start, end}`, byte offsets into the document's source text,
`end` exclusive. The content of a document may also come from other files,
such as a doc comment's. The document then lists them in `sources`, named
as `origin.source` names a file (see [Fragments](#fragments)), and a span
in one of them has a `source`, the file's index in that list, from 0.

- A plugin that returns a document it was sent keeps `sources` and each
  span's `source`. It adds files at the end only, so that spans keep their
  meaning.
- An index means nothing in another document, and neither does a span
  without one. A plugin that moves nodes into another document adds the
  files their spans are in to its `sources`, the `source` of the document
  they come from included, and sets each span's `source` anew: none for
  the receiving document's own file. It leaves out a span whose file it
  does not know.
- Nodes in a collection entry (the `inline` and `blocks` shapes) have no
  document: a writer leaves out their spans, and a reader ignores them.
- A diagnostic about a document may have a node's span as it is (see
  [Diagnostics](#diagnostics)). Nothing else has a span with a `source`:
  not `origin.spans`, nor the edits of a fix.

## Fragments

`parse` and `host/parse` may carry `fragment`: the text is a piece of a
document, not a whole file, and the result's `document.children` are the
nodes to insert where the text was (the document's `metadata` and
`sources` are not read, so no span in the result has a `source`).
`fragment.context` says which nodes:

- `"block"` (the default): block nodes. Headings make sections as in a
  document of their own, titled from level 1. The caller nests them
  under the section the fragment is inserted into, renumbering their
  titles so the highest is one level below that section's title (or 1 at
  the top level), the others at the same distance from it, none past 6.
- `"inline"`: inline nodes only. A parser that can only make blocks
  returns the children of the one paragraph it made.

`fragment.dialect_preset`, if present, names a preset of the parser's
rules the text is written for (`"doxygen"`): the parser adds the preset's
rules to its own. The names are for the sender and the parser to agree
on; a parser without a preset of that name ignores the field. The host
passes it on as it is.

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

Text that is not contiguous in `origin.source` (a doc comment, its
comment markers and indentation removed, and constructs its extractor
took out replaced by placeholders) carries `origin.spans`: pairs
`{text, source}` of spans (`start`, `end`), a run of the text and the
bytes of `origin.source` it comes from, sorted by `text.start` and not
overlapping; `origin.offset` is then unused. Each end of a span maps on
its own:

- a start at text offset `o` maps through the pair with
  `text.start <= o < text.end`, an end through the pair with
  `text.start < o <= text.end`;
- where the pair's two spans have the same length, `o` maps to
  `source.start + o - text.start`; else (a placeholder for a longer
  construct) a start maps to `source.start` and an end to `source.end`;
- an end in no pair, with only whitespace in the text between it and the
  pair before it (a paragraph's line break), maps to that pair's
  `source.end`;
- any other offset is unmapped, and the diagnostic has no span.

Fixes of such diagnostics are dropped: their edits would need the
removed markers back.

Directives and roles plugins defined apply to fragments as to
documents.

## Syntax extensions

Directives and roles (Sphinx's `versionadded`, `ref`, ...) are syntax:
only a parser can find them. Their meaning belongs to a plugin's hooks. A
parser declares the ones its format builds in (`builtins` in its `parse`
capability); a plugin defines the ones it handles in its `defines`
capability (see [Definitions and overrides](#definitions-and-overrides)).
The host settles every name and sends the plugin definitions to parsers
in each `parse` request's `syntax` field. A parser that supports syntax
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
| `options` | `{}` | Option names: `"flag"` (no value), `"value"` (may be empty) or `"required"` (a value); or `{"kind": "flag", "description": "..."}` to describe the option. |
| `content` | `"none"` | `"blocks"`: parsed as block markup; `"text"`: kept as written (code, a list of names). |
| `description` | none | What it does, in Markdown: shown in editors' completion menus and on hover. |

A role declaration has a `name` and an optional `description` (as for a
directive). A name `<domain>:*` (e.g.
`"py:*"`) defines every role of that domain (`py:func`, `py:class`, ...)
that no plugin defines by name; a role defined by name wins over a
pattern. The node's `name` is then the role as written.

What parsers make for a directive or role a plugin defines, or that no
one defines:

- A directive is a `directive` node with its `name`, `argument` (the
  arguments as one string, if any), `options` (a map from name to value:
  `true` for a flag, else the text) and, for text content, `content` (the
  text, without the trailing newline). Its children are its parsed
  content; for an inline argument, the first child is a `custom` node of
  kind `directive_argument` holding the parsed argument. Problems (an
  unknown option, a missing argument, content where none is allowed) are
  warnings; the reStructuredText parser reports them as docutils does.
- A role is a `role` node with its `name`, its `text` (backslash escapes
  removed), and the text as its one `text` child, so plain-text views of
  it (titles, ids) are right.

A built-in that no plugin overrides is made as the parser's format makes
it, from core node kinds (`note` makes an `admonition`). A plugin that
changes how notes look reads `admonition`; it does not override the
directive. Overriding is for changing what the syntax means.

The syntax per format: in reStructuredText, `.. name:: argument`, option
field lines and indented content, and `` :name:`text` ``. In Markdown,
MyST's: a fenced block whose info string starts with `{name}` (the rest is
the argument; leading `:name: value` lines or a `---` YAML block are
options; the rest is content), and `` {name}`text` ``.

A directive or role nobody defined is still a `directive` or `role` node
of its name, for a hook to find; one left after the hooks is unwrapped
with a warning (see [Lifecycle](#lifecycle)).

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
| `nodes` | Custom node kinds the plugin introduces: `{"name": "custom:mermaid", "override": true, "draws": ["html"]}`; `override` and `draws` (see [Drawing nodes](#drawing-nodes)) are optional. |
| `directives` | Directive declarations as above. |
| `roles` | Role declarations as above (`py:*` patterns included). |

A directive or role definition is its declaration map with an optional
`"override": true` beside the declaration's own fields, e.g.
`{"name": "note", "content": "blocks", "override": true}`. `override`
defaults to false and is omitted when false.

Core node kinds are defined by the document tree schema, as if by the
host. The host settles every name in this order:

1. **Parser built-ins** are the base, whatever the parsers' place in
   config order. Each parser's built-ins apply to the files it parses;
   two parsers both building in `note` is not a clash.
2. **Plugin definitions** apply in config order. A new name is simply
   defined.
3. **Redefining an earlier name** (a built-in, or a definition from a
   plugin earlier in config order) takes `"override": true` on the
   plugin's definition. Without it, a **startup error** names both
   definitions.
4. **Among overrides of one name, the last in config order wins.** The
   host logs each replacement at `info`: "extras overrides `note` (rst
   built-in)".
5. **The project can force an override** with `overrides` in the
   plugin's `[[plugins]]` entry (see [Running a plugin](#running-a-plugin)),
   for a plugin it cannot edit:

   ```toml
   [[plugins]]
   name = "my-admonitions"
   builtin = "..."
   overrides = [{ directive = "note" }, { node = "custom:admonition" }]
   ```

An override replaces a built-in in every parser that has it. An
`override: true` that replaces nothing has no effect. Custom node kinds
in `defines.nodes` follow rules 2 to 5. A role defined by name wins over
a `<domain>:*` pattern without being an override; two patterns for one
domain are a clash.

## Diagnostics

Results and the `diagnostics` notification carry diagnostics: a
`severity`, a `message`, and optionally the `source` file, a `span` in it
(or in another file, see below) and a short `code` (`"broken-link"`). Severities:

| Severity | Meaning |
|---|---|
| `error` | The build fails (after finishing, so every problem is reported). |
| `warning` | Probably a mistake; the build continues. |
| `info`, `hint` | Worth knowing. |

A diagnostic may also carry `fixes`, the preferred first: each a
`message` and `edits`, each edit a `span` in the same file and the `text`
that replaces it; a fix's edits don't overlap. A fix with `safe: true`
keeps the meaning, so tools may apply it without asking; without it, a
fix is only offered. A diagnostic with
`lint: true` is a linter's finding, not a problem with the build: hosts
never count it as a build warning or error, whatever its severity, so it
never fails a build. These fields are omitted when empty or false.

A span with a `source` (see [Spans](#spans)) is in that file of the
document's `sources`, whatever the diagnostic's own `source` says, and so
are its fixes. The document is the one in the same result, or if there is
none, the one the request sent. The host reports the problem in that file;
for a `host/parse` result, the plugin that asked does this. If the
document does not list the index, the span and the fixes are dropped, and
the problem is in the diagnostic's `source`, or else the document's.

Diagnostics of no single document, those of `hook/project` results and
`diagnostics` notifications, name the file in `source`. Their spans have
no `source`; the host drops one that has, and the fixes with it. An edit
made from a node's span leaves out its `source`: the host drops a fix with
an edit that has one.

A parser reports a document's problems in its parse result's
`diagnostics`, not as notifications: hosts cache them with the result and
replay them when it is reused, and tools such as `lsdocs lint` list them
as the document's parser problems. A notification is not cached.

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
plugin's cache inputs above, a digest of each collection the hook
reads, including the content of every `file` in it, and the format if the
hook reads it. A `hook/project`
result's key covers the collections it reads, and a `render` result's
key the format, the collections the renderer reads and the cache inputs of
the plugins that draw nodes in its markup; if one of those may not be
cached, neither may the render. A cached result keeps its
entries; files in a stash outlive the build, so a reused result that
names one still finds it.

Results of `parse`, `hook/document`, `hook/project`, `render` and `draw`
may list
`dependencies`: files they depend on besides the request (included files,
the source code of generated pages), as absolute paths or relative to the
project directory. A cached result is reused only while each is unchanged
(one that was missing must still be missing), and `lsdocs serve` rebuilds
when one changes, even outside the project directory. A directory among
them stands for the list of what is directly in it: it changes when an
entry is added or removed, not when the content of a file in it does.

## Example session

A parser plugin's session, with MessagePack values written as JSON (the
`initialize` params are shortened):

```
host -> [0, 0, "initialize", [{"protocol_version": "1.0-rc.7",
          "host": {"name": "lsdocs", "version": "0.1.0"},
          "project": {"root": "/home/me/docs", "files": ["index.txt"]},
          "config": {"dir": "/home/me/docs/.config", "name": "txt"},
          "stash": "/home/me/docs/.lsdocs-cache/stash/txt"}]]
plugin -> [1, 0, null, {"protocol_version": "1.0-rc.7",
          "plugin": {"name": "parser-txt", "version": "1.0.0"},
          "capabilities": {"parse": {"extensions": ["txt"]}, "cache": ""}}]
host -> [2, "initialized", [{}]]
host -> [0, 1, "parse", [{"source": "index.txt", "text": "Hello.\n"}]]
plugin -> [1, 1, null, {"document": {"source": "index.txt", "children": [
          {"type": "paragraph", "span": {"start": 0, "end": 6},
           "children": [{"type": "text", "value": "Hello."}]}]}}]
host -> [0, 2, "shutdown", []]
plugin -> [1, 2, null, null]
host -> [2, "exit", []]
```

The notification `initialized` with no unread collections is the
3-element array `[2, "initialized", [{}]]`, which is 16 bytes of
MessagePack:

```
93 02 ab 69 6e 69 74 69 61 6c 69 7a 65 64 91 80
```

Framed, it is preceded by its length:

```
00 00 00 10  93 02 ab 69 6e 69 74 69 61 6c 69 7a 65 64 91 80
```
