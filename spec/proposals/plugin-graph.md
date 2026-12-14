# Proposal: declared hooks and the build graph

> Protocol `1.0-rc.5` supersedes the ordering rules here: hooks of a stage are ordered by `priority`, not data flow, and `before`/`after` are gone. See `docs/superpowers/specs/2026-12-14-stage-priorities-design.md` in lsdocs.

Status: implemented in protocol `1.0-rc.2`. The design below is now
specified in `spec/wire.md`, which is authoritative.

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

The wire design (data, hooks, stages, ordering rules, running the graph,
requests, definitions and overrides, undeclared hooks, caching) is in
[`spec/wire.md`](../wire.md). What remains here is the SDK design.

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
