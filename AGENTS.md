# AGENTS.md — WebDev Useful Tools

## 0. Documentation Contract

- `README.md` is the product source of truth: user-visible behavior, acceptance criteria, supported features, limitations.
- The engineering contract is split: this file holds shared rules (stack, commands, Definition of Done, feature workflow, scope); `AGENTS.frontend.md` covers `src/`; `AGENTS.backend.md` covers `src-tauri/`.
- Current code and tests win over stale prose. If behavior changes, update `README.md` in the same change; if implementation details change, update this file.
- Do not duplicate the full product specification here. Link behavior to implementation instead.

## 1. Project Overview & Stack

- **Application:** WebDev Useful Tools / «Полезные инструменты веб-разработчика», version `<version>`.
- **Desktop runtime:** Tauri v2, Rust 2021, Windows/macOS/Linux.
- **Frontend:** SvelteKit 2 with `@sveltejs/adapter-static`, SPA mode, `ssr = false`, `prerender = false`, fallback `index.html`.
- **UI:** Svelte 5 runes, TypeScript, Tailwind CSS, CSS variables.
- **Editors:** CodeMirror 6 (`basicSetup`, JSON/XML/HTML language packages — `@codemirror/lang-xml`, `@codemirror/lang-json`, `@codemirror/lang-html` — one-dark highlight style).
- **Database:** SQLite via `rusqlite` with `bundled` feature. Not `tauri-plugin-sql`.
- **File processing:** `quick-xml 0.42`, `serde_json` with `preserve_order`. WSDL 1.1 and XSD parsing are `quick-xml`-only too, in `src-tauri/src/wsdl/`; no additional crate was added for them.
- **Tauri plugins:** `dialog`, `single-instance`, `deep-link`, `clipboard-manager`, `updater`, `keyring` (`tauri-plugin-keyring`, used from Rust only).
- **Testing:** Vitest + jsdom for frontend; Rust unit tests for DB, processing, and tray mapping.
- **Current status:** XML, JSON, URL, Compare, Share (desktop only: retention select, the `Ссылка`/`Link` result tab, memory-only uploads, viewer delete), Rest client (including `multipart/form-data` bodies with fields and file parts, and the `Raw` dump tabs for the request and for the response), WSDL client (desktop only: WSDL 1.1 import, XSD request template, tree explorer, `Headers`/`Raw` request tabs with locked binding headers, SOAP 1.1/1.2 send, response tabs with `Save`/`Copy`/`Format`/download), global variables (desktop only: plain values in SQLite, secure values in the OS credential store via `tauri-plugin-keyring`, substitution in query values, header values, bodies, Form-encode rows and multipart field values), themes, i18n, persistence, notifications, tray, single-instance, deep links, updates (desktop only: startup + navbar check, banner with install), and large-file processing are implemented. The updater's install path is unverified until a signed release with a `latest.json` asset is published.

## 2. Commands & Definition of Done

```bash
npm install
npm run dev
npm run check
npm run test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
cargo fmt --check --manifest-path src-tauri/Cargo.toml
npm run tauri dev
npm run tauri build
```

Useful variants:

```bash
npm run test:watch
npm run tauri build -- --no-bundle
npx tauri signer generate -w ~/.tauri/webdev-useful-tools.key --ci
TAURI_SIGNING_PRIVATE_KEY=~/.tauri/webdev-useful-tools.key npm run tauri build
git tag v0.3.0 && git push origin v0.3.0   # cuts the GitHub Release via .github/workflows/release.yml
```

- `npm run dev` runs Vite on `http://localhost:1420` with `strictPort: true`.
- Node is pinned to **22.20** everywhere: `.nvmrc` (`22.20`), `package.json > engines` (`>=22.20 <23`) and `node-version: '22.20'` in both `preflight` and `build`. GitHub Actions no longer uses the floating `lts/*` alias, which now resolves to Node 26, whose own `localStorage` accessor answers `undefined` unless the process got `--localstorage-file`; `src/test/setup.ts` repairs that, so the suite also passes on Node 20/24/26 (`vitest run` under another Node binary is the quickest way to prove it). In this WSL/Linux container the runtime lives in `~/.local/nodejs` (unpacked official tarball) and `~/.bashrc`/`~/.profile` put `~/.local/nodejs/bin` first in `PATH`, ahead of the distro's `/usr/bin/node`; a non-interactive shell sources neither file, so prefix a one-off command with `PATH="$HOME/.local/nodejs/bin:$PATH"`.
- If `npm run tauri dev` fails with "Port 1420 is already in use", a stale Vite is holding it. When Tauri runs on Windows while a WSL-side `npm run dev` is alive, WSL localhost forwarding reserves 1420 on the Windows side too; find it with `ss -ltnp | grep 1420` (WSL) and stop that `vite` process.
- `node_modules` installed from Windows only carries the win32 rollup/esbuild binaries, so Vitest, `npm run check` and `npm run build` fail under WSL with "Cannot find module @rollup/rollup-linux-x64-gnu". Restore them without touching `package-lock.json`: `npm pack @rollup/rollup-linux-x64-gnu@<rollup version> @esbuild/linux-x64@<esbuild version>`, then `tar -xzf <tgz> -C node_modules/@rollup/rollup-linux-x64-gnu --strip-components=1` (and `-C node_modules/@esbuild/linux-x64`), then `chmod +x node_modules/@esbuild/linux-x64/bin/esbuild`. A Windows-side `npm i` deletes these directories again; `npm ci` inside WSL is the persistent fix.
- `npm run check` runs `svelte-kit sync && svelte-check`.
- `npm run build` writes the static frontend to `build/`.
- `vite.config.ts` splits CodeMirror 6 into three `build.rollupOptions.output.manualChunks` groups —
  `codemirror-view` (`@codemirror/{view,state}`), `codemirror-features` (`codemirror`,
  `@codemirror/{commands,search}`) and `codemirror-languages` (`@codemirror/{language,lang-*,autocomplete,lint,theme-one-dark}`,
  `@lezer/*`) — so no chunk crosses the 500 kB warning threshold (largest 292 kB). `chunkSizeWarningLimit`
  is deliberately **not** raised. The grouping is forced by the dependency graph, not taste:
  `lang-*` import `@codemirror/{autocomplete,lint}` while `basicSetup` imports `@codemirror/language`,
  so putting `language`/`autocomplete`/`lint` in the features group makes Rollup report
  `Circular chunk: codemirror-features -> codemirror-languages -> codemirror-features`. Keep
  `@codemirror/{view,state}` in one group for the same reason. Plan: `docs/refactoring/bundle-size.md`.
- `npm run tauri build` also produces updater artifacts because `bundle.createUpdaterArtifacts` is `true`; that requires `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key has a password). Ship `latest.json` plus the installer and its `.sig` as release assets, or every check answers "not found".
- `cargo fmt --check` is a release gate now (phase 6): the tree is rustfmt-clean (`cargo fmt` applied tree-wide in phase 5, `reorder_imports`, width 100; `src-tauri/src/vars.rs` long test calls were reflowed by `cargo fmt` so the compact-style note is stale). `release.yml` preflight `Rust checks` runs `cargo fmt --check`, `cargo clippy -- -D warnings` (0 warnings after the phase-6 fix pass) and `cargo test`; clippy stays 0-warning for lib and tests (workspace-wide `-D warnings` clean).
- `.github/workflows/release.yml` does that shipping: a `v<version>` tag push runs preflight (`npm run test`, `npm run check`, `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, one version across the manifests, tag equals the app version, a `## [<version>]` section in both `CHANGELOG.md` and `CHANGELOG.en.md` with the two files listing the same version headings, `TAURI_SIGNING_PRIVATE_KEY` present) and then four `tauri-apps/tauri-action@v1` builds — Linux `deb`+`appimage`, Windows `msi`, macOS `app`+`dmg` for both Apple targets with ad-hoc `signingIdentity: "-"`. `workflow_dispatch` builds the same bundles but uploads them only as workflow artifacts (`tagName` is empty, so the action skips release uploads entirely). See the updater section for why the matrix is serialized and how the draft gets published.
- Rust tests live in `src-tauri/src/*.rs` and `src-tauri/src/wsdl/*.rs` under `#[cfg(test)]`.

Definition of Done for a code change:

1. The behavior matches the relevant `README.md` section and acceptance criteria.
2. `npm run test`, `npm run check`, and affected Rust tests pass.
3. Production frontend build succeeds when routes or frontend code change.
4. No new external icon/UI library and no empty SVG fragments.
5. New persistence keys, commands, or files are documented in `AGENTS.backend.md` (and in `AGENTS.frontend.md` for the client that reads them).
6. No unrelated refactors or generated artifacts are committed.

## 3. Contract Map

The engineering contract is split by layer. Read the file for the code you are about to change:

| Area | File |
| --- | --- |
| Shared rules: stack, commands, Definition of Done, feature workflow, scope | `AGENTS.md` (this file) |
| `src/`, Svelte components, stores, client services/utils, Vitest | `AGENTS.frontend.md` |
| `src-tauri/`, SQLite, IPC commands, Rust modules, release/updater pipeline | `AGENTS.backend.md` |

Cross-cutting contracts live on both sides and must change together:

- The client mirror and the Rust implementation of the same rule: `{{ name }}` substitution, tolerant XML/JSON formatting, REST validation, WSDL locked headers, layout key prefixes.
- A new Tauri command needs its Rust wrapper, the `services/` binding, the snake_case invoke name, and an entry in `AGENTS.backend.md`.
- A new persistence key or column needs `README.md`, `AGENTS.backend.md` (schema/key) and `AGENTS.frontend.md` (the client that reads it).

## 4. Adding a Feature

1. **Write the product contract first.** Add or update a `README.md` section with goal, user flow, UI states, persistence, acceptance criteria, out-of-scope items, and tests.
2. **Map the implementation.** Add an `Active feature` note or mapping here: route/component, service, util, Tauri command, DB table/key, and tests.
3. **Inspect the existing code** for the closest pattern before creating files. Prefer extending shared components over page duplicates.
4. **Implement in small slices.** Keep client-side behavior in `src/lib/utils`, Tauri/native behavior behind `src/lib/services`, and Rust-specific logic in `src-tauri/src`.
5. **Add tests at the same layer.** Formatters/diff in Vitest; DB/processor/tray mapping in Rust. Add edge cases listed in the README.
6. **Run verification.** At minimum `npm run test`, `npm run check`, and affected Rust tests; run `npm run build` for frontend changes and a Tauri dev/build smoke test for native changes.
7. **Update docs.** Remove the `Active feature` note once complete; keep README behavior and AGENTS implementation accurate.

Feature mapping template:

```md
## Active feature: <name>
- README: <section / acceptance criteria>
- Route/UI:
- Services/utils:
- Tauri command:
- SQLite table/key:
- Tests:
- Out of scope:
```

## 5. Scope & Non-Goals

- Share is desktop-only and LAN-only. Rest client runs requests through the desktop backend; the browser build has CORS-limited fallback behavior.
- Global variables are desktop-only: substitution runs in Rust and secure values live in the OS credential store. No per-project or per-request scoping, no import/export of variables, and no substitution in URL hosts, paths, query names, header names or multipart part names in v1.
- No server-side rendering, server routes, or remote backend.
- No external icon or component libraries.
- No mobile target.
- No `tauri-plugin-sql`; SQLite is owned by `rusqlite`.
- No unbounded in-memory diff for large files.
- Theme and locale remain `localStorage`-based unless persistence is explicitly redesigned.
