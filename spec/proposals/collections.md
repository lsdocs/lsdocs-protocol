# Proposal: collections, typed syntax nodes and definitions

> Protocol `1.0-rc.5` supersedes the ordering rules here: hooks of a stage are ordered by `priority`, not data flow, and `before`/`after` are gone. See `docs/superpowers/specs/2026-12-14-stage-priorities-design.md` in lsdocs.

Status: implemented in protocol `1.0-rc.3`; `spec/wire.md` is
authoritative, and this proposal is kept for its reasoning. It uses
rc.3's stage names: `1.0-rc.4` renamed them, and `assemble` is now
`index` (followed by `audit`). This replaces an earlier draft framed
around ownership (never merged); the decisions from it that still hold
are listed under [Kept](#kept).

## Why

The plugin-graph migration (`1.0-rc.2`) left follow-up issues across
the first-party plugins. Most come from plugins that need something from
each other and have no way to ask for it:

- A plugin cannot give a renderer an asset (an inline icon plugin cannot
  get its CSS linked), and plugins return files only after render, too
  late for a page to link them.
- Data that several plugins provide has no place to go. Link targets
  come from four plugins (transform-links, sphinx-addons, apidoc,
  ext-ref), each resolving references in its own hook, ordered by
  hand-written `after` rules. Icons (lsdocs-extras#8, #9, #10,
  lsdocs-render-html#13, #16) would be provided by one or more plugins
  and used by four.
- An export has one writer, so "many contribute, one reads" cannot be
  said at all.
- Every role is a `custom` node of kind `role`, so every hook that
  handles any role is sent every page with any role, and is ordered
  against every other role hook.
- A plugin's definition silently replaces a parser's built-in directive
  or role (`lsdocs-rst`'s `Parser::directive` takes precedence over a
  standard directive), so the host cannot tell a project that its
  `note` no longer does what docutils' does.

### The lens

The earlier draft answered these with ownership: who may define, change
or write what. That hid design gaps behind rules, and the rules cannot
hold anyway: a plugin is a program, and what it does outside the
protocol is beyond the host's reach. So this proposal asks instead what
a plugin needs from the host and from other plugins, and makes every
interaction **declared**. Declarations let the host order the build
correctly, warn before anything runs, and say which plugin contributed
what when something goes wrong.

## Goals

- One mechanism for plugins to hand data to each other, with many
  contributors and many readers.
- Files and assets contributed before render.
- Role and directive hooks sent only the pages, and ordered only against
  the hooks, that concern them.
- No surprise replacement of default behavior.
- Plugin authors in any language can take part; Rust authors get it
  typed for free.

### Non-goals

- Policing what a plugin does with the tree or the file system.
- Collections the protocol knows by name. The protocol defines building
  blocks; plugins define collections.
- Changing the scheduler's model (per-document pipelines, project hooks
  as barriers). Collections slot into it as exports do today.
- Settling what each stage promises (answered: see [Earlier open questions, answered](#earlier-open-questions-answered)).

### Anti-goals

- A community author having to publish more than one package to share
  data with another plugin.
- Silent drops: data written where nobody reads it, a shape mismatch, or
  a replaced built-in, none reported.
- Interactions the host cannot see before the build runs.

## Approaches considered

How plugins interact:

- **Functions a plugin declares**, called through the host (render-html
  declares `add_asset(path, kind)`). Explicit, but calls happen while
  hooks run, so the graph cannot see them: a call after the callee has
  read its list is lost unless every caller declares the call, which is
  a declared write with extra plumbing. It also needs the callee
  answering in the middle of another plugin's hook. Rejected.
- **A build-only stash** with a standard layout (`_assets/html/`), which
  renderers collect. Simple, and binary files fit, but undeclared it has
  the same ordering gap, no shape check and no record of who wrote what.
  Kept only as storage for files (see [Files](#files-and-the-stash)).
- **Collections**: named, shaped data with many writers and many readers,
  declared in hooks like exports. Chosen.

How far to take collections:

- **Add them beside exports.** Least churn, two overlapping mechanisms.
- **Unify around them** (chosen): collections replace exports, the
  `pages` export, a render result's `data`, and `assemble` files. Node
  kinds and metadata stay; the scheduler barely changes.
- **Everything is a collection**, documents and metadata included.
  Loses per-document scheduling and document filtering, the core of the
  graph. Rejected.

## Design

### Collections

A **collection** is named data with a declared shape that any hook may
write entries to and any hook may read. It is a data item:

| Item | Wire | Example |
|---|---|---|
| Collection | `{"collection": {"name": "<name>", "shape": <shape>}}` | `{"collection": {"name": "html-assets", "shape": {...}}}` |

The `export` item is removed. Collection names follow today's export
name rules (ASCII letters, digits, `-`, `_`, `.`; global to the
project).

- **Entries.** A hook result carries `entries`: a map from collection
  name to a list of entries. Document hooks and project hooks may both
  write to one collection (today's "written by document hooks and by a
  project hook" error goes away). The host wraps each entry as
  `{from, source?, value}`: `from` is the writing plugin's name (as in
  its `initialize` result), `source` the document a document hook was
  called on. A plugin cannot set either.
- **Order.** A collection's entries are ordered by the graph order of
  their writing hooks, then document source order, then their order in
  the result. Its value never depends on timing.
- **Completeness.** A collection is complete when every hook writing it
  is done. The ordering rules and errors that apply to exports today
  apply to collections unchanged (a reader ordered before a writer is a
  startup error; the export-first pass in data flow becomes
  collection-first).
- **Delivery.** As exports today: before a plugin's first hook (or
  render) that reads a collection runs, the host sends it once, with the
  request `collection` (`{name, entries}`), replacing `export`.
- **Host collections.** The host writes `pages` and reads `files`
  (below). No hook writes `pages`, and `files` always counts as read.
- **Renderers** read collections complete before render; a renderer
  reading a collection that an `assemble` hook writes is a startup
  error.
- **Caching.** A hook's cache key covers a digest of each collection it
  reads, as for exports today.

#### Shapes

Every collection item in `reads` or `writes` carries a `shape`, built
from the protocol's [generic types](#generic-types). A reader's shape
is what it requires; a writer's is what it provides. At startup, for
each reader and each writer of a collection, the host checks that the
writer's shape provides the reader's:

- every field the reader requires is in the writer's shape, with a
  compatible type (equal, or for an `enum` a subset of the reader's
  values; `list`, `map` and `record` compare element-wise);
- a field the reader marks optional may be missing from the writer;
- a field the writer marks optional is not compatible with one the
  reader requires;
- a reader's `any` accepts any writer type; a writer's `any` provides
  only a reader's `any`.

A mismatch is a startup error naming both plugins and the field. Writers
need not match each other. Before delivery, the host drops the fields a
reader's shape does not name, so each reader gets exactly its shape.
render-html can read `{path, kind}` from `html-assets` while a writer
also sends `order` for another reader.

The host checks each entry a hook writes against that hook's declared
shape; an entry that does not fit is dropped with a warning naming the
hook. (A plugin built with the SDK cannot produce one.)

No shared code is needed. Each plugin declares its own type; the host
compares structure. To find a collection's shape, an author runs
`lsdocs shapes` (new), which prints every configured plugin's
collections, readers, writers and shapes, and can print a Rust struct
to copy. A plugin's README documents its collections as it documents
its directives today.

#### Writes nobody reads

- **At startup**, the host warns once for each collection that has
  writers but no reader: "icons writes `html-assets`, which no
  configured plugin reads; its entries are dropped". Those entries are
  then dropped without further warnings.
- **The host tells each plugin which of its written collections are
  unread**, in the `initialized` notification's new params
  (`{unread: [<name>...]}`), so it can skip that work: an icon plugin
  with only a PDF renderer configured builds no CSS.
- **An entry for a collection the hook did not declare** in `writes` is
  dropped with a warning naming the hook (today an undeclared export is
  dropped silently).
- A reader of a collection nobody writes gets an empty list. No warning:
  optional inputs are normal (render-html with no asset plugins).

### Generic types

The protocol defines types to build shapes from, not collections. A
shape is a msgpack map (wire form below is a call for the builder to
refine):

| Type | Wire | Meaning, and what the host does with it |
|---|---|---|
| scalars | `"string"`, `"integer"`, `"float"`, `"boolean"` | |
| `any` | `"any"` | Any value. The host checks nothing inside it. For data the user defines, such as a page's front matter (`{"map": "any"}`), not as a way around typing. |
| list | `{"list": <shape>}` | |
| map | `{"map": <shape>}` | String keys. |
| record | `{"record": {"<field>": <shape>, ...}}` | Fields; `{"optional": <shape>}` marks one optional. |
| enum | `{"enum": ["css", "js"]}` | One of these strings. |
| `file` | `"file"` | A file in the build stash, or bytes. The host digests it for cache keys and records it as a dependency of the hook that reads it. |
| `output-path` | `"output-path"` | A safe relative path in the output. The host rejects unsafe ones. |
| `source` | `"source"` | A document's source path. The host checks it names a document. |
| `target` | `"target"` | Where a link goes: a document and/or anchor, a label, or an external URL, as `link.target` is today plus `url`. Each renderer turns it into its own link. |
| `inline`, `blocks` | `"inline"`, `"blocks"` | Document-tree content, such as a title with markup. |

New types are added in minor versions; a host that does not know a type
in a declared shape ends the session at `initialize` with an error
naming it.

### What collections replace

| Today | With collections |
|---|---|
| Exports (`PerDocument`, `Whole`) | Collections. A per-document export becomes entries from a document hook, each carrying `source`; a whole export, entries from a project hook. |
| The `pages` export | A collection the host writes after render, `{source, path: output-path, metadata: {"map": "any"}}` per page, read by `assemble` hooks. |
| A render result's `data` | Renderers write entries like hooks. The `render` capability gains `reads` and `writes` (collection items only); a render result carries `entries`. A search-index record per page is an entry. |
| `assemble` files | The `files` collection, below. |

`assemble` stays the stage for project files made from every rendered
page; it is no longer the only place files come from.

### Files and the stash

The host reads a collection `files`: `{path: output-path, content:
file}`. Any hook in any stage, or a renderer, may write to it. The host
writes every entry to the output at the end of the build. Two entries
for one path, or an entry for a path a page or copied file takes, is an
error naming both writers. (Today's rule, a taken path dropped with an
error, becomes an error that fails the build, since it is now always
avoidable by declaration.)

Each plugin gets a **stash** directory for build files, its path sent in
`initialize` (a call for the builder: under the host's build cache, one
directory per plugin, emptied at the start of a clean build). A `file`
value is a path in the writer's stash, or bytes. A plugin may read any
`file` it is given; it writes only to its own stash.

Renderer inputs then need no special mechanism. For example, inline
icons, end to end:

1. Icon-set plugins (a Font Awesome set, a brand set, a project's own
   SVG folder) write entries `{name: "fa:github", file, license}` to a
   collection `icons`, the SVGs as files in their stash. The set prefix
   keeps sets from colliding; a reader resolving an unprefixed name
   picks by config order or by its own setting.
2. extras defines the `icon` role. Its `resolve` hook reads `{"role":
   "icon"}` and `icons`, replaces each role with a `custom:icon` node,
   reports an unknown name in the document using it, and writes a
   `used-icons` entry per document.
3. Its `decorate` project hook reads `used-icons` and `icons`, writes one
   CSS file to its stash, and writes `files` (`_assets/icons.css`) and
   `html-assets` (`{path: "_assets/icons.css", kind: "css"}`).
4. render-html reads `html-assets` in its `render` capability and links
   the file from every page. Emoji, admonition icons and render-html's
   theme read `icons` the same way.

Every step is declared, so the graph orders all of it, and none of it
waits on `assemble`.

### Typed syntax nodes

The document tree gains two core node types beside `custom`:

| Node | Fields | Data item |
|---|---|---|
| `directive` | `name`, `argument?`, `options`, `content?`, children (an inline argument as first child, as today) | `{"directive": "<name>"}` |
| `role` | `name`, `text`, children (the text) | `{"role": "<name>"}`; `{"role": "<domain>:*"}` names every role of a domain |
| `custom` | `kind`, attributes, children | `{"node": "custom:<kind>"}` |

- Parsers make `directive` and `role` nodes for syntax, never `custom`
  ones; `custom` is only for nodes plugins make. The type is part of the
  name, so the directive `note`, the role `note` and the node kind
  `custom:note` never collide.
- `directive` and `role` items choose which documents a hook is sent and
  relate hooks, as node kinds do. A hook reading `{"role": "py:*"}` is
  sent only pages with a `py` role, and is related only to hooks that
  read or write `py` roles.
- A directive or role no plugin defined is still made as a `directive`
  or `role` node of its name, for a hook to find. After the last hook
  before render, the host replaces any `directive` or `role` node left
  in a document by its children, with an `unhandled-directive` or
  `unhandled-role` warning (as for `pending_reference` today; a call for
  the builder).
- A built-in that no plugin overrides is made as the parser makes it
  today, from core node kinds (`note` makes an `admonition`). A plugin
  that changes how notes look reads `admonition`; it does not override
  the directive. Overriding is for changing what the syntax means.

### Definitions and overrides

**Parsers declare their built-ins.** The `parse` capability gains
`builtins: {directives: [...], roles: [...]}`, with the declaration
shape plugins use in `defines`. Built-ins make only core node kinds.
Each parser's built-ins apply to the files it parses; two parsers both
building in `note` is not a clash.

The host settles every name in this order:

1. **Parser built-ins** are the base, whatever the parsers' place in
   config order.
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
   plugin's `[[plugins]]` entry, for a plugin it cannot edit.

An override replaces a built-in in every parser that has it. An
`override: true` that replaces nothing has no effect. Custom node kinds
in `defines.nodes` follow rules 2 to 5.

### References

- A role's definer turns its role into a `pending_reference` (domain,
  role, target), as `{"role": ...}` reader and `pending_reference`
  writer. sphinx-addons does it for `doc` and `ref`, each apidoc
  language for its domain.
- Every plugin that provides link targets writes them to one collection
  that transform-links reads (name and shape are transform-links' call,
  for example `link-targets`: `{domain, kind, name, target, title?:
  inline}`). transform-links, apidoc, sphinx-addons and ext-ref write
  it.
- **transform-links resolves** every `pending_reference` against it.
  Precedence is transform-links' setting; the default is local targets
  before external ones. A project may swap in another resolver plugin.
- The host still replaces any `pending_reference` left before render by
  its children, with `missing-reference`.

This removes ext-ref's hand-written `after("sphinx-addons/*")` and
`after("transform-links/apply")`, and most role readers' `custom:role`
reads.

### Declarations are required

`reads` and `writes` are required on every hook; an empty list means
none. The `any` data item and its default for omitted declarations (a
remnant of the migration to declared hooks, "Undeclared" in
`spec/wire.md`) are removed.

`*` is reserved as a glob in node items: `{"node": "*"}` names every
known doctree node, that is every core kind, every defined custom kind,
and `directive` and `role` nodes of any name. It is for hooks that
expand their own placeholders into content of any kind, such as a
parsed doc comment, which can hold other plugins' directives and roles.
It covers no key of a document's `metadata` map (front matter and
hook-written keys such as `toc`), no collection and not the document
set; a hook that also writes those names them. A hook writing `{"node": "*"}` is related to
every hook that reads or writes a node, so it runs one at a time with
them in its stage: slow, never mis-ordered. Reading `{"node": "*"}` does
not narrow which documents a hook is sent.

The `<domain>:*` pattern for roles stays as it is; `*` alone is not a
role name.

### Changing nodes

Any hook may change any node, core kinds included, if it declares it.
`writes` names every node kind, directive, role or metadata key a hook
changes **or produces**: a hook turning `custom:og` into `custom:new`
writes both, so the graph orders hooks reading `custom:new` after it.
The host still does not check results against `writes`: declarations
are input to the scheduler, and their accuracy is the plugin's
responsibility.

### SDK

- `Collection<T>` replaces `PerDocument<T>` and `Whole<T>`. `T` derives
  `Shape` (built from the generic types, with `File`, `OutputPath`,
  `Source`, `Target`, `Inline`, `Blocks` provided by the SDK).
  `hook.reads(&C)` / `hook.writes(&C)` declare the item with its shape;
  `ctx.add(&C, entry)` accepts only a `T`; readers get `Vec<Entry<T>>`
  with `from` and `source`.
- The context exposes whether a written collection is unread, from
  `initialized`.
- A `Stash` handle writes files into the plugin's stash and returns a
  `File`.
- Typed handles for directive and role items (`Role::domain("py")`).

## Kept

From the earlier draft, unchanged:

- **One instance per plugin.** Collections no longer require it (a
  second instance would add more entries), but it keeps configuration
  simple. Closes as not planned: lsdocs-transform-links#20,
  lsdocs-sphinx-addons#28, lsdocs-ext-ref#21, lsdocs-apidoc#22 (the
  instance part), and the instance part of lsdocs-transform-nav#14.
- **apidoc node kinds per language** (`custom:py-api-item`, ...): the
  language plugin defines them; apidoc's override and the host's special
  case for it (`lsdocs/crates/runtime/src/definitions.rs`) go.
  render-html stops special-casing `api-item`.
- **Hook declarations may depend on settings** (lsdocs-plugin-sdk#47).
- **Every configured renderer renders** every document
  (lsdocs/lsdocs#32), replacing "the first renderer renders".
- **A project's language is `en`** unless configured; translation is an
  i18n plugin's job (lsdocs/lsdocs#51).

## Earlier open questions, answered

1. *Ordering after a change of kind*: `writes` names produced kinds
   ([Changing nodes](#changing-nodes)).
2. *Which core kinds a plugin may change*: any, declared.
3. *The plugin-side override flag*: stays; it is how a plugin opts in to
   replacing earlier behavior ([Definitions](#definitions-and-overrides)).
4. *Reads that are not filters* (lsdocs-protocol#37,
   lsdocs-transform-links#18, lsdocs-ext-ref#20, lsdocs-sphinx-addons#25,
   #26, lsdocs-extras#21): still open; typed roles remove the role cases.
   Revisit after this lands.
5. *What each stage promises*: completion. Stages are barriers named
   `draft`, `edit`, `layout`, `index` and `audit` (protocol 1.0-rc.4);
   see lsdocs `docs/superpowers/specs/2026-12-14-stage-barriers-design.md`.

## Open

- **How render-html orders assets** it collects (an `order` field, or
  config order of the writers).

## Calls made in writing this up

Not discussed; decided here, open to change:

- A path clash in `files` fails the build (today: dropped with an
  error).
- Unhandled `directive` and `role` nodes are unwrapped before render
  with a warning, as `pending_reference` is.
- Unread collections reach plugins in `initialized` params.
- No warning for a reader of a collection nobody writes.
- An entry that does not fit its hook's declared shape is dropped with
  a warning.
- A host that does not know a generic type in a shape ends the session.
- The shape wire form and the stash layout sketched above.

## Left to the builder

- The exact wire form of shapes, and their JSON Schema in
  `schema/protocol/`.
- The stash's location and lifetime, and how `file` bytes vs paths are
  encoded.
- `lsdocs shapes`' output format.
- Diagnostic codes for the new warnings and errors.
- Migrating first-party plugins: every export becomes a collection;
  every hook declares `reads` and `writes`; the `any` writers (apidoc's
  and sphinx-addons' `apply`) write `{"node": "*"}` plus any metadata
  keys they set;
  every `custom:role` reader reads `{"role": ...}`; `assemble` file
  writers write `files`; parsers declare built-ins and make `directive`
  and `role` nodes; lsdocs-doctree gains the two node types.
