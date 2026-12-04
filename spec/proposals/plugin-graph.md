# Proposal: declared hooks and the build graph

Status: design, for review (2026-12-04). Not implemented. Targets protocol
`1.0-rc.2`.

## Why

The protocol is still a release candidate. Its plugin model was a first
guess: capabilities are flags that switch callbacks on
(`transform.each` really means "I collect"; `render.all` subscribes to one
hook), and the only ordering signal is the order of `[[plugins]]` in
`lsdocs.toml`. We now know enough about what plugins need (toc, nav,
links, highlight, sphinx-addons, apidoc, ext-ref) to design it
deliberately, so it can grow without breaking changes after 1.0.

The goal is that each plugin says enough about itself for the runtime to
draw the build as a graph, and schedule from that graph.

What the scheduling looks like today (`lsdocs/crates/host/src/lib.rs`):
parse and render are parallel across documents; transforms run one
plugin at a time in config order, each as read-all, conclude, apply-all,
so N transformers make about 3N whole-project barriers and nothing
overlaps.

## Goals

- **Declared hooks.** A plugin lists its hooks; each says its scope, its
  stage, what data it reads and what it writes.
- **A build graph.** The runtime derives the order of hooks from those
  declarations, runs unrelated hooks at once, and only waits for every
  document where a hook really needs every document.
- **Readable ordering.** Named stages plus optional `before` / `after`,
  as markdown-it orders its rules. No priority numbers.
- **Explicit overrides.** Defining a name (node kind, directive, role)
  that is already defined is an error unless the definition is marked as
  an override.
- **Well-formed declarations by construction.** The SDKs build
  declarations from types (enums, constructors), not strings. The wire
  uses typed objects that JSON Schema can validate.
- **Deterministic output.** The output and the order of diagnostics do
  not depend on timing, as today.

## Non-goals

- **Checking that a plugin does what it declared.** Declarations are input
  to the scheduler. Accuracy is the plugin author's responsibility; the
  SDK types keep declarations well-formed, nothing more.
- **Building several projects in one run** (a monorepo of projects that
  cross-link). One `lsdocs.toml`, one run. Cross-project links go through
  `ext-ref` inventories. But see the constraint on `scope` below.
- **Plugin-defined stages.** The stage list is fixed by the spec;
  `before` / `after` covers finer ordering.
- **Changing `parse`, `render` or `host/parse`.** They keep their places
  at either end of the graph.

## Anti-goals

- A duplicate definition silently resolved by falling back on another
  plugin's definition (today: the first plugin in config order wins a
  directive or role name).
- Priority numbers on an unknown scale (Sphinx's `priority=500`,
  docutils' `default_priority`).
- A build whose output depends on which hook finished first.
- A declaration so fiddly that authors routinely get it wrong: the
  defaults must be safe (see "Undeclared").

## Constraints

- Protocol rules: maps keyed by field name, unknown fields ignored,
  optional fields omitted. Release candidates may break anything; after
  1.0 only additions.
- `scope` is an enum that must be able to gain a value (a future
  `workspace`) as an addition, so receivers treat an unknown scope as an
  error at `initialize`, not a crash.
- A plugin written from `spec/wire.md` alone (no SDK, e.g.
  `lsdocs/examples/plugins/txt-parser`) must still be possible.
- `max_concurrency` stays per plugin and covers all of its hooks.
- The `host/parse` caveats (no nesting limit; a parser at its
  `max_concurrency` asking itself waits forever) are unchanged.

## Approaches considered

| | Approach | Why not / why |
|---|---|---|
| A | Keep the hooks, make the subscription list explicit, order with `after: [plugin]`. | Couples plugins by name; the host still cannot tell two plugins are independent, so concurrency stays limited. |
| **B** | **Hooks declare their data flow (reads / writes); the runtime builds a graph.** | **Chosen.** One declaration drives ordering, concurrency and cache keys; new plugins slot in without hand-tuned config order. |
| C | Host-defined stages only. | Coarse; two plugins in one stage fall back to config order. Kept as part of B's ordering, not on its own. |
| - | Sphinx-style open event bus with priorities. | The vague callback registration this replaces; gives the scheduler nothing. |

Ordering within B, considered separately: integers on a documented scale
(rejected: still magic numbers); named stages only (too coarse); **named
stages plus optional `before` / `after`** (chosen; markdown-it's
`ruler.before` / `ruler.after`).

## Design

### Vocabulary

| Term | Means |
|---|---|
| hook | One thing a plugin does during the build, declared at `initialize`. Replaces `parse/transform/each`, `parse/transform/all`, `render/transform/each`, `render/transform/all`. |
| data | What a hook reads or writes: a node kind, a metadata key, an export, or the document set. |
| export | Named data a hook produces for other hooks (its own plugin's or others'): an inventory of objects, a set of labels. Replaces the per-plugin `collected` value. |
| definition | A plugin's claim to a name: a node kind, a directive or a role. |

### Data

On the wire a data item is a one-key map:

| Item | Wire | Example |
|---|---|---|
| Node kind | `{"node": "<kind>"}` | `{"node": "section"}`, `{"node": "custom:mermaid"}` |
| Metadata key | `{"metadata": "<key>"}` | `{"metadata": "toc"}` |
| Export | `{"export": "<name>"}` | `{"export": "py-objects"}` |
| Document set | `{"documents": {}}` | written by a hook that generates documents |
| Everything | `{"any": {}}` | see "Undeclared" |

Node kinds use the names `Node::kind` gives today (`"heading"`,
`"custom:<kind>"`). Export names are non-empty, made of ASCII letters,
digits, `-`, `_` and `.`, and global to the project; the host provides
one export of its own, `pages` (see "Stages").

### Hooks

`initialize.result.capabilities` gains `hooks`, a list of:

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Unique within the plugin, e.g. `"toc"`. Referenced as `<plugin name>/<id>`. |
| `scope` | yes | `"document"`: called once per document. `"project"`: called once, after everything it reads is complete. |
| `stage` | yes | One of the stages below. |
| `reads` | no | Data items. Omitted means `[{"any": {}}]`. |
| `writes` | no | Data items. Omitted means `[{"any": {}}]`. |
| `before`, `after` | no | Hook references (`"<plugin>/<id>"`) or `"<plugin>/*"`. A reference to a plugin that is not configured is ignored. |

The plugin name in a reference is the plugin's own name (its
`initialize` result `plugin.name`), not its name in `lsdocs.toml`, so
references survive renaming in config. A reference matches every
instance of that plugin.

Which documents a document hook is sent: those containing a node kind
named in its `reads` (as the document is when the hook's turn comes), or
every document if its `reads` names no node kind. `any` does not count as
naming one, so `[{"any": {}}, {"node": "heading"}]` relates the hook to
everything but is only sent documents with a heading. This replaces
`transform.nodes`.

Exports are delivered (below) only when named in `reads`; `any` alone
delivers none.

### Stages

In order:

| Stage | Before render | For | Examples |
|---|---|---|---|
| `structure` | yes | Shape the tree and the document set: sections, toctrees, generated documents, numbering. | sphinx-addons' toctree, apidoc's generated pages |
| `resolve` | yes | Turn references into links, collect and use inventories. | links, ext-ref, pending_reference resolvers |
| `decorate` | yes | Presentation derived from the finished tree. | toc, nav, highlight |
| `assemble` | no, after render | Project files made from every rendered page. | sitemap, search index, objects.inv |

`assemble` hooks have `project` scope only and read the `pages` export:
one entry per rendered page (`source`, `path`, `metadata`, and the
`data` its `render` result carried), as `render/transform/all` gets
today.

### Ordering rules

Two hooks are **related** if one writes a data item the other reads or
writes (`any` overlaps everything), or a `before` / `after` names one
from the other. Unrelated hooks are not ordered: they may run at once.

Related hooks are ordered by, in turn:

1. **Stage**: an earlier stage first.
2. **`before` / `after`**.
3. **Data flow**: a writer before a reader of the same item, when the
   flow goes one way only. When each writes something the other reads
   (two hooks that both rewrite `section`, say), this rule does not
   decide.
4. **Config order** of their plugins, then the plugin's own order of
   its hooks.

A rule only applies where the earlier rules leave the pair unordered.
Startup errors, naming the hooks involved:

- a `before` / `after` that contradicts stage order (a `decorate` hook
  `before` a `structure` hook);
- a cycle among `before` / `after`;
- a hook that reads an export ordered before a hook that writes it (an
  export is only read once complete);
- an export written both by document hooks and by a project hook, or by
  two project hooks (its shape would be ambiguous).

Across stages a reader may come before a writer of a node kind or
metadata key; it then sees the tree as it was before the write.

The resulting order is fixed at startup, so it never depends on timing.
`lsdocs build --graph` (or a debug log) prints it.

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
  `export` (`{name, value}`); the SDKs keep it and hand it to the
  plugin's hooks. Hook requests do not carry export values.
- **Same document, unrelated hooks.** Hooks that write no node kind
  return metadata changes or export values, not a document, so the host
  may run them at once on one document and merge their results
  (unrelated means their metadata keys differ). Hooks that write node
  kinds on one document run one after another, in graph order.
- **Generated documents.** A project hook that writes `documents`
  returns new documents, which join the set and go through every
  document hook ordered after it. Hooks ordered before it never see them.
  Paths are checked and `metadata.generated` set as today.
- **Normalization.** Link targets are set again after a hook that writes
  `{"node": "link"}` (or `any`), not after every hook.
- **Missing references** are reported after the last pre-render hook, as
  today.
- **Determinism.** Results and diagnostics are gathered in graph order,
  then source order.

### Example: navigation

What `transform-nav` does today with read, conclude and apply becomes
three hooks, and the scheduler sees each step:

| Hook | Scope | Stage | Reads | Writes |
|---|---|---|---|---|
| `nav/entries` | document | `decorate` | `node:section`, `metadata:title` | `export:nav-entries` |
| `nav/tree` | project | `decorate` | `export:nav-entries` | `export:nav-tree` |
| `nav/apply` | document | `decorate` | `export:nav-tree` | `metadata:nav` |

`nav/entries` runs on each document as soon as that document is through
the hooks before it. `nav/tree` waits for every document's entry.
`nav/apply` waits for `nav/tree`; hooks unrelated to the nav (`highlight`,
say) never wait for any of it.

### Requests

| Method | Kind | Direction | Params | Result |
|---|---|---|---|---|
| `hook/document` | request | host -> plugin | `{hook, document}` | `{document?, metadata?, exports?, diagnostics, dependencies}` |
| `hook/project` | request | host -> plugin | `{hook}` | `{exports?, documents?, files?, diagnostics, dependencies}` |
| `export` | request | host -> plugin | `{name, value}` | nil |

- `hook/document` result: `document` when the hook writes a node kind (or
  `any`); otherwise `metadata`, a map of the keys it changes (`null`
  removes a key); `exports`, a map from export name to this document's
  value.
- `hook/project` result: `files` only in `assemble` (output files, as
  `render/transform/all` returns today). Files are merged with the
  renderer's first, then in config order; a path already taken is
  dropped with an error, as today.
- Removed: `parse/transform/each`, `parse/transform/all`,
  `render/transform/each`, `render/transform/all`, and the
  `transform` capability. `render.all` is removed; a renderer that wants
  a site-wide file declares an `assemble` hook.

### Definitions and overrides

`capabilities` gains `defines`, replacing `syntax`:

| Field | Holds |
|---|---|
| `nodes` | Custom node kinds the plugin introduces: `{"name": "custom:mermaid", "override"?: bool}`. |
| `directives` | Directive declarations as today, plus `override`. |
| `roles` | Role declarations as today (`py:*` patterns included), plus `override`. |

Core node kinds are defined by the doctree schema, as if by the host.

- Two definitions of one name, neither an override: **startup error**
  naming both plugins.
- An override replaces the definition it shadows. Among several
  overrides of one name, the **last in config order wins**; the host logs
  the winner at `info`.
- The project can mark a definition as an override for a plugin that
  does not, to settle a clash between plugins it cannot edit:

  ```toml
  [[plugins]]
  name = "my-admonitions"
  builtin = "..."
  overrides = [{ directive = "note" }, { node = "custom:admonition" }]
  ```

- A role declared by name still wins over a `<domain>:*` pattern without
  being an override; two patterns for one domain are a clash.

The merged directives and roles go to parsers in `parse.syntax`, as
today.

### Undeclared

A hook with no `reads` / `writes` reads and writes `any`: it is related
to every hook in its stage, so it runs serialized by config order, as
transforms do today. Slow, never mis-ordered. The SDKs make `any` an
explicit choice (`Reads::Any`) rather than the silent result of a
forgotten field.

### Caching

The cache key of a `hook/document` result covers the document, the
plugin's existing cache inputs, and a digest of each export the hook
reads. A `hook/project` result's key covers the exports it reads. Results
keep listing `dependencies` as today.

### SDKs

The SDKs are rewritten around hooks: a plugin is its parser, its
renderer, its definitions and its hooks, and the declaration is the API.
Declarations are built from types; strings appear only for names the
author makes up (metadata keys, export names, custom kinds), and those go
through constructors that check their form.

**A hook's result type follows from its declaration.** A document hook
that writes no node kind returns a metadata patch (plus export values)
and cannot return a document; one that writes a node kind (or `any`)
returns the document. The SDK picks the handler signature from the
builder, so a mismatch does not compile (Rust, TypeScript) or fails at
registration (Python, Lua).

**Exports are typed handles, local to a plugin.** `Export<T>` names an
export and its Rust type; the plugin's writer returns `T` (or, from a
document hook, one entry of a per-document map) and its readers get it
decoded. Another plugin that reads the same export declares its own
handle with its own type (`Export::<MyView>::named("py-objects")`) and
decodes the wire value into that: no plugin depends on another's crate,
and domains stay decentralized (each plugin defines its own roles and
data; the wire is the only contract).

Rust:

```rust
const NAV_ENTRIES: Export<Entry> = Export::per_document("nav-entries");
const NAV_TREE: Export<Tree> = Export::project("nav-tree");

Plugin::new("transform-nav", "1.0.0")
    .hook(Hook::document("entries", Stage::Decorate)
        .reads([node(Kind::Section), metadata("title")?])
        .writes_export(&NAV_ENTRIES), entries)      // fn(&Document, &Context) -> Entry
    .hook(Hook::project("tree", Stage::Decorate)
        .reads_export(&NAV_ENTRIES)
        .writes_export(&NAV_TREE), tree)            // fn(&BTreeMap<String, Entry>, &Context) -> Tree
    .hook(Hook::document("apply", Stage::Decorate)
        .reads_export(&NAV_TREE)
        .writes([metadata("nav")?]), apply)         // fn(&Document, &Tree, &Context) -> MetadataPatch
```

Python:

```python
NAV_TREE = Export("nav-tree")

@plugin.hook("apply", scope=Scope.DOCUMENT, stage=Stage.DECORATE,
             reads=[NAV_TREE], writes=[Metadata("nav")])
def apply(document, ctx) -> dict:      # a metadata patch: writes no node kind
    tree = ctx.export(NAV_TREE)
    ...
```

Node.js / TypeScript: the same shapes; `Export<T>` is generic, and the
handler's return type follows from `writes`. Lua: the same shapes,
untyped. `Kind` / `Node` constants come from the doctree schema, so a
typo does not compile or import.

## Migration

Staged, so `lsdocs` builds at every step:

1. The SDKs gain the hook API above as their main API, and keep today's
   (`Transformer`, `Renderer::render_all`, `OutputFiles`, `syntax`, the
   bindings' `read` / `transform` / `render_all`) in a `legacy` module
   (Rust) or namespace (bindings), documented as deprecated and to be
   removed. Legacy plugins run unchanged and in today's order:

   | Old | Becomes, in stage `resolve` |
   |---|---|
   | `read` | document hook `read`: reads `any` (plus the `nodes` filter), writes `any`, returns its data as export `<config name>.collected` |
   | `conclude` | project hook `conclude`: reads `any` and that export, writes `any` |
   | `apply` | document hook `apply`: reads `any` (plus the `nodes` filter, and the export if the plugin reads), writes `any` |
   | `render_all` / `OutputFiles` | project hook `files` in `assemble`: reads `pages` |
   | `syntax` | `defines.directives` / `defines.roles`, not overrides |

   Every legacy hook relates to every other, so they run in config
   order, as transforms do today. What changes for them: a directive or
   role declared by name by two plugins is a startup error until one is
   an override. Fallback declarations meant to give way to a fuller
   plugin (the Python-domain stand-ins used when apidoc-python is off)
   should be `<domain>:*` patterns, which a role declared by name beats
   without an override.
2. Each first-party plugin is ported to declared hooks on its own. A
   port must leave the sample site (`lsdocs/tests/site`) rendering
   byte-identically; a difference means a declaration is wrong.
3. When no first-party plugin uses it, the `legacy` module is removed in
   a release of the SDKs.

## Left to the builder

- The exact Rust trait and builder shapes in `lsdocs-plugin-sdk`, within
  "SDKs" above (the toc port tests in each binding are the acceptance
  check).
- How the runtime represents and walks the graph, and how it bounds
  queued work (today `in_parallel` caps at twice the CPU count).
- Schema, fixture and `spec/wire.md` updates; the protocol version
  becomes `1.0-rc.2`.
- Each first-party plugin's declarations, checked by the sample site
  rendering byte-identically.
- The `--graph` output format.
