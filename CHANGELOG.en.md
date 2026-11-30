# Changelog

All notable changes to WebDev Useful Tools. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
versions follow [Semantic Versioning](https://semver.org/).

This file is the English half of the release notes; `CHANGELOG.md` is the Russian half. Both must
carry the same version headings in the same order — `preflight` in `.github/workflows/release.yml`
compares them and fails the run when they drift. The section of the current version must exist by the
moment the `v<version>` tag is pushed: `preflight` checks it in both files before anything is built,
and `publish` puts both languages into the GitHub release description. The same two sections go into
`latest.json` as `notes` (English) and `notes_i18n.en` / `notes_i18n.ru`, which is the text the
in-app update banner shows in the interface language.

## [Unreleased]

### Changed

- **Release notes** are bilingual: the release body carries English and Russian, and
  `latest.json` carries `notes` (English) plus `notes_i18n.en` / `notes_i18n.ru`; the update banner
  follows the UI language and falls back to `notes` when a localized text is missing.
- **The WSDL client's request `Raw` tab** reads its dump as XML: the payload of the exchange is
  always the SOAP envelope, so the envelope's tags and attributes are highlighted while the request
  line and the header block above it stay plain text. An empty dump stays plain text, and the tab
  still has no `Format` button.

## [0.3.0] — 2026-11-29

### Added

- **Global variables (desktop).** The `/global-vars` page stores named values and substitutes them
  into Rest client and WSDL client requests as `{{ name }}`. A plain value lives in SQLite, a secure
  one in the OS credential store (Credential Manager on Windows, Keychain on macOS, Secret Service
  over D-Bus on Linux); the list never returns a secret, and the `Raw` preview and the stored dump of
  the sent request show it as `********`. Substitution works in query parameter values, header
  values, the JSON/XML/Text body, `Form-encode` rows and `Form` field values. Copying cURL
  substitutes plain variables immediately and asks before secure ones: replace, keep the template as
  text, or cancel the copy. A revealed value stays on screen for 15 s, edits reach the store after
  450 ms, and the expiry deadline writes what was typed first. An invalid or taken name, a template
  in an unsupported place (host, path, parameter name, header name, multipart part name), a control
  character in a substituted value and an over-long secret are explained in the UI language and never
  sent to the network.
- **Rest client: restored open tabs.** The request panel, the `Form` sub-table and the response panel
  remember the active tab of each stored row and reopen on it after a restart.
- **cURL export from the «...» menu.** On the request `Raw` tab of the Rest client and the WSDL
  client, two icons were replaced by one menu with «Copy cURL» (POSIX) and «Copy cURL.exe» (cmd.exe).
  The WSDL client can now also copy the current SOAP call: the selected endpoint address, the
  mandatory binding headers, the envelope of the selected SOAP version.
- **Notification animation.** Notifications appear and disappear with a smooth scale and fade
  (`crossfade`), and closing by button or by timer no longer blinks.
- The `npm run test:coverage` script (Vitest + `@vitest/coverage-v8`).

### Changed

- **The WSDL request template** prints more compactly: the `<!--Optional-->` marker and the
  repetition markers (`<!--Zero or more repetitions:-->`, `<!--One or more repetitions:-->`) stay at
  the end of the element's own line instead of taking a line of their own, and the marker of a
  commented `choice` branch comes out on its own line because the block has no live line.
- **The Rest client page** was split into four controlled components (`RestReqParamsUrl`,
  `RestReqParamsCommon`, `RestReqParamsBody`, `RestResponse`) plus `RestResponseView.ts` and
  `constants.ts`; behavior and markup did not change.
- **The frontend structure** moved to feature-first: `src/lib/features/*` with thin adapters in
  `src/routes/*/+page.svelte`, reusable components stayed in `src/lib/components`, and the
  documentation moved from `doc/` to `docs/`.
- **The Rust backend** was laid out into modules (`rest/`, `share/`, `processor/`, `db/`,
  `wsdl/store/`, `vars/`, `commands/`); behavior did not change, and `cargo fmt --check` and
  `cargo clippy -- -D warnings` became mandatory release workflow checks.
- **CI** builds and tests on pinned Node 24, the Vitest configuration lives in `vite.config.ts`, and
  the test environment in `src/test/setup.ts`.
- **The release description** is built from these changelog files: the workflow checks the version
  section before the builds and moves it into the release body when publishing.

### Fixed

- Rest client: `Content-Length` in the multipart request dump describes the dump itself, not the
  file size.
- Rest client: concurrent requests stay cancellable, and the `Content-Disposition` parameters
  (`filename*=UTF-8''…`) are parsed correctly.
- WSDL: `maxOccurs="0"`, the cardinality of `ref`, prefix collisions of namespace URIs and the tag of
  an unresolved type; a document left open at the end of the file is rejected instead of parsed
  halfway.
- Global variables: secrets, the queued edits and the masked dumps no longer drift apart, and a store
  failure, a missing entry and an unknown variable are reported as different reasons.

## [0.2.0] — 2026-11-26

### Added

- **Share: retention and deletion.** The `none`/`1d`/`3d`/`7d`/`always` choice on upload, the link on
  its own «Link» tab, a "memory only" upload and deleting an upload from the viewer.
- **Rest client: `Raw` tabs** for the sent request and for the response; the response `Raw` tab shows
  the whole exchange: the status line, the headers and the body as received.
- **WSDL: an operation filter** in the explorer and the full exchange on the response `Raw` tab with a
  button that formats the XML body.
- **HTML response highlighting** in the Rest client and the WSDL client (`text/html`,
  `application/xhtml+xml`).
- **Importing a multipart body** that a browser exported as a cURL command into the `Fields`/`Files`
  tables.
- **The WSDL template** in SoapUI style: a derived type contributes both the base's fields and its own
  content, `Optional`/repetition markers instead of comments, `?` placeholders instead of plausible
  samples.
- **URL** escapes and recovers reserved characters, and when decoding it expands HTML entities first.

### Fixed

- The release workflow sends `make_latest` as a string, as the GitHub API declares, so the release is
  published on the first run.

## [0.1.0] — 2026-11-23

The first public release.

### Added

- XML/JSON formatter with 2/3/4-space indentation, unescaping and escaping, large-file processing on
  the Rust backend and tolerant formatting of broken markup and broken JSON.
- URL encode/decode, Compare with line and inline diff.
- Share: an HTTP server on the local network, deep links, a built-in viewer.
- Rest client: projects and saved requests, cURL import, headers/query/cookies, JSON/XML/Text/
  Form-encode/Form bodies (multipart with files), the response, headers and the sent request.
- WSDL client: WSDL 1.1 import, the `file → service → operation` tree, the XSD-derived template, the
  `soap:address` choice, SOAP 1.1/1.2, saving the response.
- Themes, localization (ru/en), state persistence in SQLite, the tray, a single instance and updates
  through a signed installer.
