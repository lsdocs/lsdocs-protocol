# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0](https://github.com/lsdocs/lsdocs-protocol/compare/lsdocs-protocol/v0.1.0...lsdocs-protocol/v0.2.0) - 2027-01-02

### Added

- commands that are run for each plugin ([#64](https://github.com/lsdocs/lsdocs-protocol/pull/64))
- [**breaking**] formats of a build, and drawing nodes through the host ([#62](https://github.com/lsdocs/lsdocs-protocol/pull/62))
- collapsible admonitions, protocol 0.10.2 ([#61](https://github.com/lsdocs/lsdocs-protocol/pull/61))
- links in code blocks, and optional references (protocol 0.10.1) ([#55](https://github.com/lsdocs/lsdocs-protocol/pull/55))
- [**breaking**] spans in the other files of a document (protocol 0.10.0) ([#54](https://github.com/lsdocs/lsdocs-protocol/pull/54))
- a fragment names a dialect preset (protocol 0.9.1) ([#52](https://github.com/lsdocs/lsdocs-protocol/pull/52))
- [**breaking**] Origin maps text through spans (protocol 0.9.0) ([#49](https://github.com/lsdocs/lsdocs-protocol/pull/49))
- [**breaking**] protocol 0.8.0: semver versions, commands, no runtime ([#47](https://github.com/lsdocs/lsdocs-protocol/pull/47))
- optional descriptions for directives, roles and options (1.0-rc.7) ([#46](https://github.com/lsdocs/lsdocs-protocol/pull/46))
- [**breaking**] fixes say whether they are safe ([#45](https://github.com/lsdocs/lsdocs-protocol/pull/45))
- [**breaking**] diagnostics carry fixes and a lint flag ([#44](https://github.com/lsdocs/lsdocs-protocol/pull/44))
- *(protocol)* [**breaking**] protocol 1.0-rc.6: output prefixes, outside files, version request ([#42](https://github.com/lsdocs/lsdocs-protocol/pull/42))
- [**breaking**] protocol 1.0-rc.5: stage priorities and the generate stage ([#41](https://github.com/lsdocs/lsdocs-protocol/pull/41))
- *(protocol)* [**breaking**] stages as labeled barriers (1.0-rc.4) ([#40](https://github.com/lsdocs/lsdocs-protocol/pull/40))
- *(protocol)* [**breaking**] collections, typed syntax nodes and parser built-ins ([#39](https://github.com/lsdocs/lsdocs-protocol/pull/39))
- *(protocol)* [**breaking**] declare hooks and build the plugin graph ([#34](https://github.com/lsdocs/lsdocs-protocol/pull/34))
- give the project a name and version ([#32](https://github.com/lsdocs/lsdocs-protocol/pull/32))
- *(syntax)* let a role declaration cover a domain ([#30](https://github.com/lsdocs/lsdocs-protocol/pull/30))
- *(protocol)* [**breaking**] render/transform/all reaches every plugin with render.all ([#26](https://github.com/lsdocs/lsdocs-protocol/pull/26))
- *(protocol)* [**breaking**] split project from site and add fragment parsing ([#24](https://github.com/lsdocs/lsdocs-protocol/pull/24))

### Other

- a directory among the dependencies ([#53](https://github.com/lsdocs/lsdocs-protocol/pull/53))
- say "project" and "output" instead of a generic "site" ([#28](https://github.com/lsdocs/lsdocs-protocol/pull/28))
- *(spec)* serve restarts plugins when their config_files change ([#21](https://github.com/lsdocs/lsdocs-protocol/pull/21))

## [0.1.0](https://github.com/lsdocs/lsdocs-protocol/releases/tag/lsdocs-protocol/v0.1.0) - 2026-11-22

### Added

- release automation ([#3](https://github.com/lsdocs/lsdocs-protocol/pull/3))
- *(render-html)* search
- *(host)* plugin settings in .config/ (Phase 13)
- *(host)* result dependencies and site/parse (Phase 12a)
- *(sphinx-addons)* index page, toctree navigation and numbering, rubric (Phase 11)
- *(sphinx-addons)* syntax extensions and Sphinx's directives and roles (Phase 11)
- protocol 1.0-rc.0, finalized spec and docs site (Phase 9)
- *(parser-rst)* reStructuredText parser plugin (Phase 8e)
- content-hash build cache (Phase 7b)
- add site navigation and a sitemap (Phase 6b)
- check links, fill cross-references and add backlinks (Phase 6a)
- render a real site from CommonMark with templates (Phase 4)
- implement core types, msgpack codec and golden fixtures (Phase 1)

### Other

- *(protocol)* rename pipeline methods (Phase 13)
- deny unwrap, expect and panic outside tests
- parallel pipeline, faster node decoding, benchmarks (Phase 7a)
- use ASCII in comments and docs; plan parser-neutral cross-references
- License lsdocs under Apache-2.0 OR MIT
- Scaffold the lsdocs workspace (roadmap Phase 0)
