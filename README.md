# lsdocs-protocol

Part of [lsdocs](https://github.com/lsdocs), a documentation processor
built on an LSP-style protocol, whose parsers, transformers and renderers
are plugins.

The wire protocol between the lsdocs host and its plugins:

- `spec/wire.md`: the specification (envelope, framing, the methods,
  syntax extensions, configuration, versions). A plugin written from it
  alone, with no SDK, works (lsdocs' `examples/plugins/txt-parser`).
- `crates/protocol` (`lsdocs-protocol`): the message types, the
  `Request` / `Notification` traits and the msgpack codec.
- `crates/config` (`lsdocs-config`): `lsdocs.toml` parsing and validation
  (no I/O), whose types the protocol carries.
- `schema/` and `fixtures/`: JSON Schemas and golden msgpack/JSON
  messages, generated from the types by `tools/gen` (`nur gen`). Each
  release attaches `schema.tar.gz`; https://lsdocs.github.io serves them.

`PROTOCOL_VERSION` is `"0.8.0"`, a semver version: peers are compatible
by the caret rule (the same minor version before 1.0; see "Versions" in
the spec).

## Known limitations

- Transformers receive whole documents and return whole documents.
- Project-wide data (the navigation) is sent with every page.
- `overrides` in a `[[plugins]]` entry names definitions (node kinds,
  directives, roles), not hooks; there is no way to reorder or replace a
  single hook from config.

## TODO

- [ ] Send transformers only the subtrees they select, and accept patches
      back (decide with benchmarks, before 1.0).
- [ ] Share project-wide data (the navigation) once instead of per page
      (open; when the navigation's cost matters).
- [ ] Run hooks that write no node kind concurrently on one document and
      merge their metadata patches and collection entries (the spec allows it; the
      host may still run them one at a time).
