# Proposal: parser interop (fragments, named parsers, project/site)

Status: wire changes implemented in protocol `1.0-rc.1` (see
`spec/wire.md`, "Fragments"). Implemented since: the SDK's
`fragment` helpers, `{eval-rst}` in parser-myst, `include :parser:` in
lsdocs-rst and parser-rst (with an inclusion-cycle guard in parser-rst,
keyed by page and file). Not started: the Markdown dialects and apidoc's
switch to them.

## Why

Three consumers need one parser to hand text to another and splice the
result into its own tree:

- reStructuredText `include :parser:` (rst hands a file to Markdown).
  Unsupported today.
- MyST `{eval-rst}` (Markdown hands a block to rst). Unsupported today.
- apidoc: doc comments go through `host/parse` already, but as whole
  documents. The plugin unwraps `document.children`, repairs headings
  afterwards, and reports problems as "in a doc comment" with no location.

## Principles

- The interop boundary is the lsdocs document tree. No plugin is asked to
  produce docutils nodes.
- docutils conformance is a property of `lsdocs-rst` alone, measured
  against the pinned `DOCUTILS` version. Upgrading docutils is a
  deliberate bump. Neither the protocol nor the document tree promises
  anything about docutils.
- More than one extension system is accepted: `lsdocs-rst`'s in-crate
  `Directive`/`Role` traits for standalone users, the protocol's `syntax`
  capability for lsdocs.

## Vocabulary

"site" currently means four things. From now on:

| Term | Means |
|---|---|
| project | The directory holding `lsdocs.toml`, its config, sources and plugins. |
| site | Only what is rendered: `title`, `base_url`, the sitemap. |
| declared syntax | The directives and roles plugins declare, merged (the `syntax` field). |

## Wire changes

### 1. `initialize`: split `site` into `project` and `site` (breaking)

`InitializeParams.site: SiteInfo` becomes two fields:

| Field | Type | Holds |
|---|---|---|
| `project` | `ProjectInfo` | `root`, `source_dir`, `files` (moved from `SiteInfo`) |
| `site` | `SiteInfo` | `title`, `base_url` |

Spec and doc wording follows: "the site's `.config/`" becomes "the
project's `.config/`", "site directory" becomes "project directory", and
so on. The `[site]` section of `lsdocs.toml` keeps its name; it already
holds only `title` and `base_url`.

### 2. Fragment parsing (additive)

`ParseParams` and `HostParseParams` gain:

| Field | Type | Meaning |
|---|---|---|
| `fragment` | `{context: "block" \| "inline"}`, optional | Parse a piece of a document, not a whole one. Absent: a whole document, as today. |
| `origin` | `{source, offset}`, optional | Where the text really comes from, for diagnostics. |

Fragment results:

- The nodes are `result.document.children`. Metadata is not read.
- `block`: block nodes. Headings make sections as usual, and the caller
  inserts them where the handoff happened, so they nest under the
  current section. This is what docutils' `include :parser:` does
  (`custom_parse`: a separate document, its own transforms, children
  spliced in).
- `inline`: inline nodes only. A parser that can only make blocks
  returns one paragraph's children.
- The host does not normalize a fragment (ids, link targets); that
  happens on the document it ends up in.

`origin`:

- `source`: the file the text comes from, named as a diagnostic's
  `source` is: relative to the source directory, or absolute for a file
  outside it (a `.rs` or `.h` file). `Diagnostic.source` is widened to
  allow the absolute form.
- `offset`: the byte offset of the text in `source`. Diagnostic spans
  are `offset` + the span in the fragment text.
- Node spans stay relative to the fragment text. Remapping them is the
  caller's job, since only the caller knows where the text sits in its
  own document.

### 3. `host/parse`: named parser and nested calls (additive)

- `HostParseParams` gains `parser`: an optional plugin name from the
  project config. When present, the host sends the request to that
  plugin (an error if it does not parse `extension`). When absent, the
  first parser taking `extension` in config order, as today. `files`
  globs are not consulted either way.
- The host forwards `fragment` and `origin` in the `ParseParams` it
  sends.
- A parser may send `host/parse` while handling `parse`. The host cannot
  tell which request a `host/parse` is made for (msgpack-rpc carries no
  such link), so it does not cap nesting; a parser that hands included
  files to other parsers guards against include cycles itself. The
  existing `max_concurrency` warning extends to cycles between parsers
  (md -> rst -> md with each at its limit). A host-enforced cap would
  need a depth echoed back by plugins; left out until a cycle is
  possible (today only rst `include` reads files).

The protocol version becomes `1.0-rc.1`.

### 4. Declared syntax applies to fragments

Every `parse`, fragments included, carries the full declared syntax.
How a directive or role is written is the dialect's business (below);
whether it is available is not.

## Plugin changes (no wire impact)

### lsdocs-rst / parser-rst

- `lsdocs-rst` gets a handoff callback for foreign parsers. Its
  standalone default handles only rst.
- In `parser-rst`, the callback leaves a placeholder node (extension,
  text, the `include`'s span). Converting to the lsdocs tree fills each
  placeholder with a `host/parse` block fragment, with `origin` set to
  the included file.
- Known limitation: docutils shares its name and id tables with the
  included document, so rst references can resolve to targets inside
  it. With placeholders, `lsdocs-rst` cannot see those targets. Such
  references become links with an unresolved `label` target for the host
  or a transformer, and do not raise "Unknown target name" while a
  placeholder exists.

### lsdocs-markdown

- `{eval-rst}` becomes a built-in directive: a `host/parse` block
  fragment with extension `rst`. Its content is one contiguous slice of
  the source, so node spans shift by the content's offset.
- A `dialect` setting, `myst` by default. Selecting a dialect for some
  files needs no host change: list the plugin twice with different
  settings and `files` globs.

  ```toml
  [[plugins]]
  name = "md-doxygen"
  builtin = "parser-myst"   # settings: dialect = "doxygen"
  files = ["api/**"]

  [[plugins]]
  name = "markdown"
  builtin = "parser-myst"   # dialect = "myst" (default)
  ```

- Dialects `doxygen` and `jsdoc`, one implementation with two profiles.
  pulldown-cmark has no syntax hooks, so they work in two passes: block
  commands are rewritten before parsing (`\code ... \endcode` and
  `\verbatim` to fences), inline commands are read from text events.

  | | Commands | Built-in inline | Declared role | Declared directive |
  |---|---|---|---|---|
  | doxygen | `\` and `@` | `\c`/`\p` code, `\b` bold, `\e`/`\a`/`\em` emphasis, `\ref`/`#name` reference | `\name word`, `\name{text}` | `\name argument` + paragraph, or `\name ... \endname` |
  | jsdoc | `@` only | `{@link X}`, `{@linkcode X}`, `{@linkplain X}` | `{@name text}` | `@name argument`, content up to the next tag |

  References come out as role nodes with no domain; apidoc adds the
  domain after parsing. A dialect's built-in commands win over a declared
  name of the same spelling, with a warning.

### apidoc

- `doc_format` accepts a parser plugin name as well as an extension, and
  is sent as `host/parse`'s `parser`. apidoc-clang and
  apidoc-typescript default to a `doxygen`/`jsdoc` instance when one is
  configured.
- Description pieces are parsed as block fragments, short pieces
  (parameter and return descriptions) as inline fragments, with `origin`
  set to the comment's file and offset. The heading repair and the
  paragraph unwrapping go away.
- The language plugins stop translating their dialect into MyST role
  syntax; the dialect parsers read it directly. This removes the
  dependency on MyST being the `md` parser.
- The docstring splitter (`docstring.rs`) keeps unknown block tags in
  the description, so a declared `@versionadded` reaches the parser.

## Open questions

- How myst-parser treats headings inside `{eval-rst}`; match it once
  checked.
- Doxygen's own inline commands take one word; `\name{text}` is our
  invention.
- Per-file dialect in front matter (`dialect: doxygen`): deferred until
  someone needs it.

## Order of work

1. Protocol: all wire changes above, `nur gen`, spec text. Then the
   plugin SDK (Rust and Python bindings) and the host.
2. lsdocs-markdown: `{eval-rst}` (exercises nested `host/parse` and
   fragments end to end).
3. lsdocs-rst / parser-rst: `include :parser:`.
4. lsdocs-markdown dialects, then apidoc's switch to them.
