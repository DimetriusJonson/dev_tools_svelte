# AGENTS.backend.md — WebDev Useful Tools backend

> Part of the engineering contract. Shared rules: `AGENTS.md`. Frontend contract: `AGENTS.frontend.md`. Product behavior: `README.md`.

This file covers `src-tauri/`: the Tauri v2 shell, SQLite schema and storage, IPC commands, REST/SOAP execution, WSDL/XSD parsing, the global-variable keyring layer, file processing, the share server, the updater/release pipeline and Rust tests. Client-side mirrors of these rules live in `AGENTS.frontend.md`.

## B1. Directory Map (`src-tauri/`)

```text
src-tauri/
├── Cargo.toml
├── tauri.conf.json
├── capabilities/default.json
├── icon-source.png                       # source PNG for icon generation
├── icons/                                # generated bundle + app-icon.svg
└── src/
    ├── main.rs
    ├── lib.rs                            # tray, single-instance, DB init, commands, deep link, WSDL fetch state, keyring plugin
    ├── db/                               # schema, editor/settings CRUD, shared_uploads CRUD, WSDL schema, layout_state
    │   ├── mod.rs                        # core: AppDb, schema/ensure_column, CRUD fn; `#[cfg(test)] pub(crate) mod dbtests;`
    │   └── dbtests.rs                    # #[cfg(test)] zone moved out of db.rs (budget, ≤700): 13 #[test] + helpers
    ├── layout.rs                         # resizer sizes: LayoutSize, MIN_PANE_PX, key prefixes, read/write/delete + cmd_get_layout/cmd_save_layout, inline #[cfg(test)] mod tests
    ├── processor/                        # large-file XML/JSON processing (split of the 1332-line processor.rs)
    │   ├── mod.rs                        # core (~286): ProcessResult, escape_xml_text/escape_json/decode_entities/unescape_json, stream_json_pretty/stream_xml_pretty/write_temp, process_file/process_large_file/save_text_file; `pub(crate) mod format; pub(crate) mod xml; use xml::*; #[cfg(test)] pub(crate) mod processortests;`
    │   ├── format.rs                     # core (~295): JsonLayout + format_json_tolerant/parse_json_value/split_json_junk/with_json_junk/json_shape_score/json_tolerant_candidate/serialize_json_value/json_unescape_candidates/format_json_content
    │   ├── xml.rs                        # core (~548): XmlToken/XmlNode enums+structs, tokenize_xml/read_tag/markup_token/build_tolerant_tree/serialize_virtual/format_xml_tolerant/format_xml_content/escape_content/process_content + general_ref_text
    │   └── processortests.rs             # #[cfg(test)] zone moved out of processor.rs (16 #[test]); `use super::*;` + direct `use super::format::{...}` / `use super::xml::{...}` for the test-only names
    ├── share/                            # share interfaces, deep link, upload/viewer commands, server state (split of the 941-line share.rs)
    │   ├── mod.rs                        # core (~451): Retention/DeepLinkTarget/ShareServerState/ShareStore types + cmd_* wrappers, `pub(crate) mod links; #[cfg(test)] pub(crate) mod sharetests;`
    │   ├── links.rs                      # core (~323): is_lan_ipv4/normalize_server/normalize_id/build_deep_link/parse_deep_link/language_for/viewer_response/list_network_interfaces + sanitize/filename/content_type/validate/upload_result/store_upload/focus_main_window/handle_deep_link_urls/install_deep_link_handler (pub(crate)); lib-visible names re-exported from mod.rs, test-only names imported directly in sharetests.rs
    │   └── sharetests.rs                 # #[cfg(test)] zone moved out of share.rs (11 #[test])
    ├── rest/                             # REST projects/requests persistence, multipart encoding, execution, cancellation
    │   ├── mod.rs                        # core (~205 after phase 7e): Rest* structs, DEFAULT_USER_AGENT, pub(crate) use leaves; cmd_* wrappers moved to commands/rest.rs
    │   ├── body.rs                       # multipart body encode + dump
    │   ├── content.rs                    # body/content-type resolution, language detection
    │   ├── db.rs                         # SQLite CRUD for rest_projects/requests/* tables
    │   ├── dbtests.rs                    # #[cfg(test)] leaf (13 #[test])
    │   ├── httptests.rs                  # #[cfg(test)] leaf (16 #[test], raw dumps/status line/masked length)
    │   ├── prepare.rs                    # prepare_call, resolve_body, headers, substitution gates
    │   ├── resttests.rs                  # #[cfg(test)] leaf (13 #[test])
    │   ├── subst.rs                      # {{ name }} substitution + masked/mirror helpers (rest-side; crate-level vars/ leaves keep crate-level names, no `mod vars` leaf — E0255)
    │   ├── tabs.rs                       # request/multipart/response tab codes + normalizers
    │   └── url.rs                        # normalize_rest_url, query/cookie builders, RFC validation
    ├── commands/                       # phase 7e+7g: Tauri cmd_* wrappers, move-only out of the two cores
    │   ├── mod.rs                        # `pub(crate) mod rest; pub(crate) mod wsdl;`
    │   ├── rest.rs                       # 15 REST cmd_* wrappers (pub(crate), CancelRegistry begin/clear/cancel promoted pub(crate)); generate_handler! paths in lib.rs read commands::rest::cmd_*
    │   └── wsdl.rs                       # 12 WSDL cmd_* wrappers (pub(crate), phase 7g move-only out of wsdl/mod.rs core); WsdlFetchState::cancel/queue_cancellation promoted pub(crate); generate_handler! paths in lib.rs read commands::wsdl::cmd_*
    ├── share.rs                          # interfaces, deep link, upload/viewer commands, server state
    ├── vars/                           # global-variable CRUD, keyring secret store, `{{ name }}` scanner and substitution (split of the 1374-line vars.rs, plan docs/refactoring/vars.md)
    │   ├── mod.rs                      # core: KEYRING_SERVICE/SECRET_MASK/MAX_* constants, GlobalVar/GlobalVarInput/VarValues, SecretStore trait, module wiring + `pub use` of the public surface (crate::vars::* paths unchanged)
    │   ├── secret.rs                   # KeyringSecrets, check_secret_size (keyring layer; SecretStore impl stays next to the trait in mod.rs)
    │   ├── template.rs                 # is_valid_name, template_at, template_names, has_template, substitute, decoded_braces, first_template_name (scanner/substitution layer, no DB, no Tauri)
    │   ├── url.rs                      # substitute_url, form_encode, form_decode (URL layer)
    │   ├── values.rs                   # load_values (request-time variable read)
    │   ├── db.rs                       # find_row/duplicate_name/duplicate_error/count_rows/read_one/list (SQL layer, no keyring, no policy)
    │   ├── crud.rs                     # validate_name/create/update/delete/reveal (orchestrates db + keyring)
    │   └── varstests.rs                # #[cfg(test)] zone moved out of vars.rs verbatim (39 #[test]); `use crate::vars::*` + `use crate::vars::db::duplicate_error` replace the old `use super::*` names
    ├── commands/vars.rs               # 5 cmd_* Tauri wrappers (move-only out of vars/mod.rs, phase 8; generate_handler! paths in lib.rs read commands::vars::cmd_*)
    ├── update.rs                         # restart_app command used outside Windows after an update installs
    ├── wsdl/
    │   ├── mod.rs                        # WSDL models/constants + WsdlFetchState (cmd_* wrappers moved to commands/wsdl.rs in phase 7g); `pub(crate) mod store;`
    │   ├── parser.rs                     # WSDL 1.1 `XmlDom` arena, `parse_wsdl`, `fetch_wsdl`
    │   ├── xsd/
│   │   └── mod.rs                      # XSD index + template generator — hybrid (phase 7d-xsd DONE by user choice «гибрид»): core (1367 rows, uncut) + `#[cfg(test)] pub(crate) mod zone_tests { … }` holding the verbatim 939-row test zone (no leaf split, no visibility promotions, no reexports — zone 1:1 as in xsd.rs; super::* keeps parent-private names visible), whole file 2309 = documented budget exception (pattern vars.rs 1374; release.yml enforces fmt/clippy/test, not wc -l)
    │   └── store/                          # WSDL import persistence (split of the 1607-line store.rs)
    │       ├── mod.rs                      # core (~287): WsdlProject/File/Service/Operation/Endpoint/State rows, `import_file(…, reset_templates)` + `count_edited_templates`, `pub(crate) mod rows; pub(crate) mod persist; pub(crate) mod state; use rows::*; use persist::*; use state::*; #[cfg(test)] pub(crate) mod storetests;` — the cmd_* wrappers live in `commands/wsdl.rs`
    │       ├── rows.rs                     # core (~78): ID_SEPARATOR + decode_headers/next_sort_order/select_service_tree/select_operation_detail/state_for_write/state_for_read/summary_of/workspace_services_and_files/template_for
    │       ├── persist.rs                  # core (~563): 12 command bodies — list/create/rename/delete_projects, list/delete/import_wsdl_files, get_wsdl_operation, save/clear_wsdl_operation_state, save/drop_wsdl_response + locked_headers/soap_action_for_call/editable_for_save/merge_locked_headers/kept_endpoint_ids/reimported rows + start_wsdl_import/fetch_wsdl/workspace_uri/import_error; `write_tree`/`persist_file` take `reset_templates`
    │       ├── state.rs                    # core (~316): display_name/operation_keys/read_state/select_wsdl_operation/edited_templates_count + session state (WsdlFetchState/cancel/clear, select_operation_detail re-applies locked headers)
    │       └── storetests.rs               # #[cfg(test)] zone moved out of store.rs (14 #[test]); `use super::*;` + leaf-only use-bundle from the original header (SOAP_VERSION_11, Connection), lock_error stays mod.rs-only; `persist`/`persist_with_reset`/`edited` helpers
    └── http_server.rs                    # axum share server on port 3030: GET reads + DELETE by id

src-tauri/tests/http_client.rs            # reqwest/axum plain-HTTP round trip
screenshots/                              # design references, not automated tests
static/favicon.svg
CHANGELOG.md                              # Russian release notes: the `## [<version>]` section becomes the «Русский» half of the release body
CHANGELOG.en.md                           # English release notes: same version headings, same order; becomes the «English» half and `latest.json > notes`
.github/workflows/release.yml             # tag-triggered builds, signed updater manifest, release publish
```

## B2. SQLite and storage

### SQLite

- Database file: `webdev-useful-tools.db` in `app_handle.path().app_data_dir()`.
- Initialized once in `src-tauri/src/lib.rs` via `db::init_schema`.
- Schema is idempotent (`CREATE TABLE IF NOT EXISTS`); there is no migration framework yet, so a new column on an existing table goes through `db.rs::ensure_column` (`PRAGMA table_info` + guarded `ALTER TABLE`), called from `init_schema`. `CREATE TABLE IF NOT EXISTS` never alters an existing table, so without `ensure_column` an installed app would keep the old shape and every read of the new column would fail.
- `AppDb` is a `Mutex<Connection>` managed by Tauri state.

```sql
CREATE TABLE IF NOT EXISTS editor_state (
  tool_key TEXT PRIMARY KEY,
  content TEXT NOT NULL DEFAULT '',
  indent INTEGER NOT NULL DEFAULT 4,
  opt_format INTEGER NOT NULL DEFAULT 1,
  opt_unescape INTEGER NOT NULL DEFAULT 0,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS app_settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS shared_uploads (
  id TEXT PRIMARY KEY,
  filename TEXT NOT NULL,
  content_type TEXT NOT NULL,
  data BLOB NOT NULL,
  size INTEGER NOT NULL,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
  expires_at DATETIME
);

CREATE TABLE IF NOT EXISTS rest_projects (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS rest_requests (
  id TEXT PRIMARY KEY,
  project_id TEXT,
  name TEXT NOT NULL DEFAULT '',
  method TEXT NOT NULL DEFAULT 'GET',
  url TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  body_type TEXT NOT NULL DEFAULT 'json',
  save_response INTEGER NOT NULL DEFAULT 0,
  response_body TEXT,
  response_headers TEXT NOT NULL DEFAULT '[]',
  raw_request TEXT,
  response_status_line TEXT,
  request_tab TEXT NOT NULL DEFAULT 'headers',
  multipart_tab TEXT NOT NULL DEFAULT 'fields',
  response_tab TEXT NOT NULL DEFAULT 'response',
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS rest_request_properties (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  request_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  value TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS rest_request_form (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  request_id TEXT NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  value TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS rest_request_multipart (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  request_id TEXT NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  value TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS rest_request_files (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  request_id TEXT NOT NULL,
  name TEXT NOT NULL DEFAULT '',
  path TEXT NOT NULL DEFAULT '',
  filename TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS global_vars (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  secure INTEGER NOT NULL DEFAULT 0,
  -- Always '' when secure = 1: the value is only ever in the keyring.
  value TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_global_vars_name
  ON global_vars(name COLLATE NOCASE);

CREATE TABLE IF NOT EXISTS wsdl_projects (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS wsdl_files (
  id TEXT PRIMARY KEY,
  project_id TEXT,
  name TEXT NOT NULL,
  source_url TEXT NOT NULL,
  raw_xml TEXT NOT NULL DEFAULT '',
  parse_warnings TEXT NOT NULL DEFAULT '[]',
  sort_order INTEGER NOT NULL DEFAULT 0,
  imported_at DATETIME DEFAULT CURRENT_TIMESTAMP,
  UNIQUE(project_id, source_url)
);

CREATE TABLE IF NOT EXISTS wsdl_services (
  id TEXT PRIMARY KEY,
  file_id TEXT NOT NULL,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS wsdl_operations (
  id TEXT PRIMARY KEY,
  service_id TEXT NOT NULL,
  name TEXT NOT NULL,
  soap_action TEXT NOT NULL DEFAULT '',
  input_element TEXT NOT NULL DEFAULT '',
  output_element TEXT NOT NULL DEFAULT '',
  input_template TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS wsdl_endpoints (
  id TEXT PRIMARY KEY,
  operation_id TEXT NOT NULL,
  url TEXT NOT NULL,
  soap_version TEXT NOT NULL DEFAULT '1.1',
  binding TEXT NOT NULL DEFAULT '',
  port_name TEXT NOT NULL DEFAULT '',
  sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS wsdl_operation_state (
  operation_id TEXT PRIMARY KEY,
  endpoint_id TEXT,
  request_body TEXT NOT NULL DEFAULT '',
  headers TEXT NOT NULL DEFAULT '[]',
  save_response INTEGER NOT NULL DEFAULT 0,
  response_body TEXT,
  response_headers TEXT NOT NULL DEFAULT '[]',
  raw_request TEXT,
  response_status_line TEXT,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS layout_state (
  key TEXT PRIMARY KEY,
  width INTEGER,
  height INTEGER,
  updated_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
```

Rest storage:

- `rest_requests.body` is only the JSON/XML/Text editor buffer. Form-encode rows are never serialized into it.
- `rest_request_form` holds the Form-encode tab table (`name`, `value`, `sort_order`) independently of the text buffer; `write_form` drops rows with a blank name, like header rows.
- `rest_request_multipart` holds the Form tab's **Fields** table and `rest_request_files` its **Files** table (`name`, `path`, `filename`, `sort_order`); `write_multipart` and `write_files` drop blank names too. Only the path and the display name are persisted — never file bytes — and the browser's runtime `File` is stripped by `services/rest.ts::storedFileRow` and by `/rest/+page.svelte::toUpdate`, because `JSON.stringify` would otherwise write `{}` and the row would look loaded.
- Unnamed header, Form-encode and Form (multipart/file) rows are therefore not persisted and vanish after a restart, while unnamed `Query`/`Cookies` values survive in the URL and in the `Cookie` header as `=value`. Both are reported as `name-required`, so nothing disappears without a visible reason.
- `init_schema` migrates legacy `rest_request_properties` rows with `kind = 'form'` into `rest_request_form` and deletes them. Only `kind = 'header'` is written today.
- `rest_requests.response_status_line` holds the status line of the stored answer (`HTTP/1.1 200 OK`) because the Raw response tab is rebuilt from the stored mirror and the version of the exchange is nowhere else. `save_rest_response` writes NULL for an empty line — "no status known" is NULL, not `''` — and `clear_rest_response` NULLs it with the rest of the answer. Databases written before this column gain it through `ensure_column`, so an installed app keeps its saved body and simply rebuilds the dump without a first line (`db.rs::adds_the_status_line_column_to_an_older_database`).
- `wsdl_operation_state.response_status_line` is the same contract on the SOAP side: the WSDL response `Raw` tab rebuilds the exchange from the stored body, headers and this line, and the version of the call is nowhere else. `store.rs::save_response` writes NULL for an empty line (via `optional_status_line`, like `save_rest_response`), `drop_response` NULLs it with the rest of the answer, and `read_state` reads it with `COALESCE(response_status_line, '')`. Databases written before this column gain it through `ensure_column` (`db.rs::adds_the_status_line_column_to_an_older_wsdl_state`), so a saved answer keeps its body and simply shows no first line.
- `rest.rs::resolve_body` (client mirrors: `utils/http/raw-dump.ts::resolveRequestBody`, `services/rest.ts::wireBody`) gives form rows priority when `body_type = 'form'`: the wire body is `encode_form_urlencoded(form)`, the default content type is `application/x-www-form-urlencoded`, and the text buffer is ignored and left untouched.
- `resolve_body` returns `ResolvedBody { wire: Vec<u8>, dump: String }` and `PreparedCall.body` is `Vec<u8>`, because a multipart body mixes text parts with file bytes. For `body_type = 'multipart'` the wire bytes come from `encode_multipart` (fields first, then files, in table order, boundary from `multipart_boundary()` = a fresh `Uuid::new_v4()`), the dump replaces every file payload with `<bytes of path>` so the raw-request preview keeps the framing without the payload, and `Content-Length` is the real `wire.len()`. Client mirrors: `resolveRequestBody` returns `''` for multipart, `buildMultipartPreview` renders the dump text with the same framing, and the preview `Content-Length` is the dump's own byte length — file sizes are unknowable client-side.
- `rest.rs::prepare_headers` retains and re-adds a user `Content-Type` when `body_type = 'multipart'` so the generated `multipart/form-data; boundary=…` always wins; the browser `fetch` path and `buildCurl` drop the user's content type for the same reason.
- `rest_requests.request_tab`, `multipart_tab` and `response_tab` record which tab of the request panel, of the `Form` sub-tables and of the response panel was open. Codes are lowercased and checked against the panel's own list on every write and read by `rest.rs::normalize_request_tab`, `normalize_multipart_tab` and `normalize_response_tab`; a code outside that list — the empty string of a draft written before the columns existed, or a hand-edited row — reads as the first tab, so the panel never renders a tab it does not have. `utils/http/types.ts::normalizeRequestTab`/`normalizeMultipartTab`/`normalizeResponseTab` mirror the same lists (`REQUEST_TABS`, `MULTIPART_TABS`, `RESPONSE_TABS`), and `services/rest.ts::normalizeDraft` and `loadLocal` run them so a legacy localStorage record also reads back as the first tab. In `rest/request-store.svelte.ts` `selectRequest` restores the codes instead of resetting, `setRequestTab`/`setMultipartTab`/`setResponseTab` patch the row through the shared 450 ms debounce, `toUpdate` sends all three, and `rest/response-store.svelte.ts::run` switches the response panel to `Response` and persists that choice.


## B3. Tauri commands

All commands use `#[tauri::command(rename_all = "snake_case")]`. Frontend invokes snake_case argument names.

| Command | Arguments | Returns |
| --- | --- | --- |
| `get_editor_state` | `tool_key` | `EditorState \| null` |
| `save_editor_state` | `tool_key`, `content`, `indent`, `opt_format`, `opt_unescape` | `void` |
| `get_setting` | `key` | `string \| null` |
| `set_setting` | `key`, `value` | `void` |
| `process_large_file` | `input_path`, `output_path`, `mode`, `indent`, `do_format`, `do_unescape`, `do_escape` | `ProcessResult` |
| `save_text_file` | `path`, `content` | `void` |
| `list_share_interfaces` | — | `NetworkInterface[]` |
| `get_share_server_status` | — | `ShareServerStatus` |
| `restart_share_server` | — | `ShareServerStatus` |
| `upload_share_content` | `content`, `filename`, `content_type`, `server`, `retention` | `ShareUploadResult` |
| `upload_share_file` | `path`, `server`, `retention` | `ShareUploadResult` |
| `load_shared_upload` | `server`, `id` | `SharedUploadResponse` |
| `download_shared_upload` | `server`, `id`, `path` | `void` |
| `delete_shared_upload` | `server`, `id` | `void` |
| `consume_pending_deep_link` | — | `DeepLinkTarget \| null` |
| `clear_pending_deep_link` | — | `void` |
| `list_rest_projects` | — | `RestProject[]` |
| `create_rest_project` | `name` | `RestProject` |
| `rename_rest_project` | `id`, `name` | `void` |
| `delete_rest_project` | `id` | `void` |
| `list_rest_requests` | — | `RestRequest[]` |
| `create_rest_request` | `draft` | `RestRequest` |
| `update_rest_request` | `request` | `void` |
| `rename_rest_request` | `id`, `name` | `void` |
| `delete_rest_request` | `id` | `void` |
| `duplicate_rest_request` | `id` | `RestRequest` |
| `save_rest_response` | `id`, `body`, `headers`, `raw_request`, `status_line` | `void` |
| `clear_rest_response` | `id` | `void` |
| `execute_rest_request` | `method`, `url`, `headers`, `body`, `body_type`, `form`, `multipart`, `files` | `RestResponse` |
| `cancel_rest_request` | — | `boolean` |
| `download_rest_response` | `method`, `url`, `headers`, `body`, `body_type`, `form`, `multipart`, `files`, `path` | `u64` |
| `restart_app` | — | `void` |
| `list_wsdl_projects` | — | `WsdlProject[]` |
| `create_wsdl_project` | `name` | `WsdlProject` |
| `rename_wsdl_project` | `id`, `name` | `void` |
| `delete_wsdl_project` | `id` | `void` |
| `list_wsdl_files` | — | `WsdlFileSummary[]` |
| `import_wsdl` | `project_id`, `url`, `reset_templates` (`Option<bool>`, omitted = `false`) | `WsdlImportResult` |
| `count_wsdl_edited_templates` | `id` | `number` |
| `delete_wsdl_file` | `id` | `void` |
| `cancel_wsdl_fetch` | — | `boolean` |
| `get_wsdl_operation` | `operation_id` | `WsdlOperationDetail` |
| `save_wsdl_operation_state` | `operation_id`, `endpoint_id`, `request_body`, `headers`, `save_response` | `void` |
| `save_wsdl_response` | `operation_id`, `body`, `headers`, `raw_request`, `status_line` | `void` |
| `clear_wsdl_response` | `operation_id` | `void` |
| `list_global_vars` | — | `GlobalVar[]` |
| `create_global_var` | `name`, `secure`, `value` | `GlobalVar` |
| `update_global_var` | `id`, `name`, `secure`, `value` | `GlobalVar` |
| `delete_global_var` | `id` | `void` |
| `reveal_global_var` | `id` | `string` |
| `get_layout` | `key` | `LayoutSize \| null` (`{width, height}`) |
| `save_layout` | `key`, `width`, `height` | `void` |

`LayoutSize` carries `width` and `height`, each `null` when that axis does not apply to the key, and both are **whole pixels**: a drag measures through `getBoundingClientRect`, so a browser zoom hands back e.g. `678.6`, which the command's `i64` argument rejects — the pages round inside `clamp*` and `services/layout.ts::whole` rounds again on the way in and out, folding a non-finite size to `null`. `save_layout` drops a negative size to `NULL`, refuses a row whose two sizes are both `NULL` by deleting it, and never rewrites a value the user set by hand — the `MIN_PANE_PX` clamp runs on read (`layout.rs::read_layout_size`), not on write.
`ProcessResult` contains `output_path`, `bytes_in`, `bytes_out`.
`ShareServerStatus` contains `running`, `port`, `error`. `ShareUploadResult` contains `id`, `link`, `server`, `filename`, `size`, `stored` (`false` for a memory-only upload) and `expires_at` (`None` for memory-only or "Always"). `SharedUploadResponse` adds `viewer`, `language`, `content`, `raw_url`, `created_at` and the same `stored`/`expires_at`, so the viewer can say "only in memory" or "available until …". Both upload commands take `retention` as a string and fail with `Unknown retention option` for a code `parse_retention` does not know — the frontend only ever sends the five codes in `RETENTION_OPTIONS`. `delete_shared_upload` goes over HTTP, so it answers `Upload not found` on 404 and `Share server is unavailable: …` when the listener is gone.
`RestRequest`, `RestRequestDraft` and `RestRequestUpdate` carry `multipart: Vec<RestProperty>` and `files: Vec<RestFileRow>`; both fields are `#[serde(default)]` so requests and localStorage records saved before the Form tab still deserialize. `execute_rest_request` and `download_rest_response` take `multipart`/`files` as `Option<…>` and treat `None` as empty, so callers that only send JSON/XML/Text/Form-encode bodies keep working unchanged.
`WsdlFileSummary` carries `id`, `project_id` (`''` = the "no project" bucket), `name`, `source_url`, `warnings`, `services[]` and `imported_at`; `WsdlService` carries `operations[]`, and `WsdlOperation` carries `soap_version`, `soap_action` and `endpoint_count` — no template and no URLs, so the tree stays cheap. `WsdlOperationDetail` adds `input_template`, `input_element`, `output_element`, `endpoints[]` and `state`; `WsdlImportResult` adds `reimported` and `warnings`.
`GlobalVar` carries `id`, `name`, `secure`, `value` (`null` for a secure variable, so the list never contains a secret) and the two timestamps. `create_global_var`/`update_global_var` take `value` as an optional string: omitting it keeps the current value, `""` clears it.

## B4. WSDL import and storage

- Parsing lives only in Rust (`src-tauri/src/wsdl/`), on `quick-xml` with no extra crate. `parser.rs` builds one `XmlDom` arena of elements with resolved namespaces and never matches on prefixes; `xsd.rs` indexes the schema and renders the request template; `store/` owns all SQL.
- Limits in `wsdl/mod.rs`: `MAX_WSDL_BYTES = 5 MiB`, `FETCH_TIMEOUT_SECONDS = 30`, `MAX_TEMPLATE_DEPTH = 32`, `MAX_TEMPLATE_ELEMENTS = 2000`, `MAX_WSDL_ELEMENTS = 20 000`, `MAX_NESTING_LEVEL = 512` (`parser.rs`). Only WSDL 1.1 with SOAP 1.1/1.2 bindings is parsed; a WSDL 2.0 root namespace answers `wsdl2:`.
- `fetch_wsdl` shares `rest.rs::normalize_rest_url`, so only `http`/`https` are fetched, and answers prefixed reasons that the frontend maps to i18n keys by prefix (`utils/wsdl.ts::describeErrorText`): `not-url:`, `malformed:`, `not-wsdl:`, `wsdl2:`, `no-operations:`, `cancelled`, `timeout:`, `connect:`, `network:`, `http:`, `too-large:`, `encoding:`. The texts stay English on the wire like the other service messages; an unmapped prefix (e.g. `client:`) is shown verbatim through `wsdl.import.failed`. Fetch failures never write a row.
- `WsdlFetchState` (Tauri state, `wsdl/mod.rs`) cancels an import two ways: `cancel()` fires the `oneshot` of the running fetch, and when nothing runs `cancel_wsdl_fetch` still queues a flag that the *next* `import_wsdl` consumes before touching the network. `cancel.clear()` runs on every exit path, so a stale flag cannot poison a later import. This is a separate channel from `cancel_rest_request`.
- Inheritance is applied in both directions: `xsd.rs::derivation` returns `Derivation { base, attributes, content }` — the type named on `base`, the attributes the derivation declares, and its own group children, collected by `composite(extension_node, context, depth + 1)` — and `complex()` merges them as inherited fields → the derivation's added fields → its attributes. Reading only `base`, as this used to, dropped every element a `complexContent` extension declares over its base, so a derived request wrapper printed the base's requisites without the body element that carries the actual request. `base` is resolved before the derivation's own content, so the element budget reaches the (usually shorter) base first and a truncated template still shows the base fields rather than a deep body. A `base` naming a built-in type goes through `builtin_leaf` rather than `resolve`, which would answer `unknown-type:decimal` for a type the XSD namespace defines. `complex()` keeps `Definition.text`, the flag that a `simpleContent` extension inherits a value from its simple base, and `Field.text` carries it to the printer: a `Composite` with only attribute children prints the placeholder inside the tag, so `Currency="?"` and `>?<` appear together.
- The printer writes a SoapUI-shaped template. Every leaf, attribute and text value is `PLACEHOLDER` (`?`): `builtin_type` only decides whether a type is printable, and there is no `builtin_sample` table to guess `text`/`0`/`2026-01-01` from — do not reintroduce plausible samples, the user replaces `?` or deletes the tag. `Printer::entry` appends a marker to the element's own line instead of commenting the block out: `<tag>?</tag> <!--Optional-->` for `minOccurs="0"` (the element stays live markup), the `<!--Zero or more repetitions:-->` / `<!--One or more repetitions:-->` marker at the end of the single copy of an `unbounded` element (the first when `minOccurs="0"`, the second otherwise), and `REPETITIONS` copies with no marker for a finite `maxOccurs > 1` — the block already shows it is a list. A `choice` prints every branch commented out under `<!--Choice:-->`. Attributes always print inline as `name="?"`, optional ones included: there is no `attribute_notes` list, because an attribute the user does not need is deleted with its tag. `Kind::Unknown` remains comment-only.
- Warnings are part of a successful import, not an error: `import-external`, `no-binding:<svc>::<port>`, `no-address:…`, `no-port-type:…`, `no-input:<svc>::<port>::<op>`, `unknown-type:<local>`, `cycle:<local>`, `depth-limit`, `element-limit`. They are stored as a JSON array in `wsdl_files.parse_warnings` and mapped to keys by `utils/wsdl.ts::describeWarningText`.
- Ids are deterministic: `service_id = <file>::<service name>`, `operation_id = <service>::<operation name>`. Re-importing the same URL in the same project keeps the file id and therefore all operation ids and their stored state, and `kept_endpoint_ids` reuses an endpoint id whenever the operation still points at the same URL with the same SOAP version. It reports `reimported: true`; the template column is rewritten, while `request_body`, `headers` and `endpoint_id` are not touched.
- `import_wsdl` takes `reset_templates: Option<bool>` (`None` = `false`, so the plain import button is unchanged). When it is `true` — the file menu's «Обновить» answered «Да» — `write_tree` rewrites `wsdl_operation_state.request_body` of **every** operation of that file to the freshly generated `input_template` inside the same transaction: all-or-nothing per file, never per operation, and `endpoint_id`, `headers`, `save_response` and the stored response are left alone. `count_wsdl_edited_templates` (`store::count_edited_templates` → `state.rs::edited_templates_count`) counts the state rows of a file whose `trim(request_body)` is neither empty nor equal to that operation's `input_template`; an operation never opened has no state row, so it never counts as edited and a refresh of a file nobody filled in asks nothing.
- `''` project id is stored as NULL and compared with `project_id IS ?1`, because plain `=` never matches NULL. `UNIQUE(project_id, source_url)` therefore cannot dedupe the no-project bucket — `find_file` is what prevents a duplicate row there.
- `wsdl_operation_state` is created lazily on the first `get_wsdl_operation` of an operation, and `select_operation_detail` re-applies the locked headers on every read, so the stored `headers` array only ever holds user rows plus the recomputed mandatory ones. Locked rows are never persisted as such — `editable_for_save` drops a user row whose name case-insensitively clashes with `Content-Type`/`SOAPAction`, and `merge_locked_headers` writes mandatory rows first.
- `store.rs::locked_headers`, `soap_action_for_call`, `editable_for_save`, `merge_locked_headers` and `locked_header_names` mirror `utils/wsdl.ts` (`lockedHeadersFor`, `soapActionForCall`, `editableForSave`, `mergeLockedHeaders`, `lockedHeaderNames`); change both sides together, as `utils/wsdl.test.ts` and the `store.rs` tests pin the same values.
- Deletes cascade inside one transaction: `remove_project` deletes the project's files and each file's tree and states, `remove_file`/`remove_tree` delete endpoints → operations → services → states. SQLite has no foreign keys here.
- SOAP execution is **not** a WSDL command: `/wsdl/+page.svelte` builds the envelope with `buildEnvelope`, merges the locked headers with `mergeLockedHeaders` and calls `executeRestRequest({ method: 'POST', body_type: 'xml', form: [] })`; abort uses `cancelRestRequest`. A non-2xx answer (a `soap:Fault` with HTTP 500) is returned by `rest.rs` as a response, not an error.
- `services/wsdl.ts` is desktop-only: every call throws `WSDL support is available in the desktop app only` when `isWsdlSupported()` (`isTauriRuntime()`) is false, so the browser bundle never invokes these commands and `/wsdl` renders the desktop stub. Selection is persisted with `get_setting`/`set_setting` under `wsdl.activeProject` and `wsdl.activeOperation`; the pure `resolveWsdlSelection` looks the stored operation up across all visible files, so an operation that moved to another project reopens the project that owns it.

## B5. Global variables and substitution (backend)

- `src-tauri/src/vars.rs` owns CRUD (`list`/`create`/`update`/`delete`/`reveal`), the name grammar (`is_valid_name`: ASCII letters, digits, `_`, first character not a digit, at most `MAX_NAME_CHARS = 64`), the `{{ name }}` scanner (`template_names`, `has_template`, `first_template_name`), and the substitution itself (`substitute`, `substitute_url`). `GlobalVar.value` is `None` for a secure row, so the frontend never receives a secret in the list.
- Secrets go through the `SecretStore` trait so tests use `MemorySecrets`; `KeyringSecrets` calls `tauri_plugin_keyring::KeyringExt::keyring()` with service `KEYRING_SERVICE = "app.webdev.usefultools.global-vars"` and account = the variable's UUID id. Renaming therefore never touches the stored secret, and the keyring is never reachable from the frontend — no capability entry is needed. On Linux the plugin needs a Secret Service provider over D-Bus (GNOME Keyring or KWallet); `tauri-plugin-keyring`'s desktop backend answers `Ok(None)` both for "no entry" and for "no credential store", so a machine without one silently creates a secure row whose reveal answers `''`. That is why the page distinguishes an empty entry (`vars.emptySecret`) from a store failure (`secret-store:`) rather than inventing an error the plugin cannot report.
- An empty secure value is never written: `create`/`update` skip `set_password` for an empty value, clearing a revealed secret deletes the entry, `reveal` answers `Ok("")` when the entry is missing (so the user can type one into an empty revealed field), and `load_values` reports `secret-missing:<name>` for a secure row with no entry. `secret-missing:` therefore means "this system has no secret stored", not "the store is broken" — `vars.secretMissing` says so and names the Linux requirement — while `secret-store:` is the failure prefix for a store that could not be reached, and a value longer than `MAX_SECRET_CHARS = 2048` **characters** answers `secret-too-large`. The limit counts characters, not bytes, because `vars.secretTooLarge` promises characters to the user and the Windows Credential Manager limit is a character count — a 2048-character Cyrillic secret is accepted. `check_secret_size` guards only the writes **into** the store (`create`/`update` when `secure`), never the secure → plain move: SQLite has no size limit, so refusing to move an already-stored secret out of the keyring would strand it.
- `update` treats `value: null` as "do not touch the value" and `value: Some("")` as "clear it". Switching plain → secure copies the buffer into the keyring and empties the column; secure → plain moves the secret into the column and deletes the entry (the frontend asks for confirmation first). `delete` removes the row and tolerates a missing keyring entry, so a variable whose secret was already lost still disappears. `duplicate_error` turns the `UNIQUE` violation of `idx_global_vars_name` into `duplicate-name:<name>` at every INSERT/UPDATE site, because the frontend's 450 ms debounce can race a name another row took; the name keeps the case the user typed (`validate_name` trims but does not lowercase), so the message names what they wrote.
- Substitution happens only in `rest.rs::prepare_call`, after the URL is parsed and before the request is built: query values, header values, the body, `form` rows and `multipart` field values. Parsing goes through `rest.rs::normalize_url_with_vars`, which wraps `normalize_rest_url`: a template in the **host or port** makes `Url::parse` fail, so that failure is re-read as `unresolved-template:<name>` when the part before `?`/`#` carries a template — the same reason the client guard already gives, instead of an unmapped "Invalid URL" toast. `substitute_url` itself refuses a template in the host with `unresolved-template:host` and one in a query **name** with `unresolved-template:<name>`, and `reject_unsupported_templates` refuses one in the URL path or in a header **name** — `Url::parse` percent-encodes braces in the path, so the check runs on `vars::decoded_braces(url.path())`. Part names and file rows are checked **only when `body_type == "multipart"`**: a leftover file row of another body type is never sent, and refusing it would block a JSON request. Likewise `substitute_body(body, body_type, …)` returns the buffer untouched for `form` and `multipart`, because `resolve_body` sends the tables there — a template in a buffer nobody sends must not block the send, and `referenced_var_names` picks its scan source the same way. Unknown names answer `unknown-var:<name>` and the request is not sent.
- Two value maps are built per request: `VarValues.real` for the wire and `VarValues.masked` (secure values replaced by `SECRET_MASK`) for the raw-request dump written to `rest_requests.raw_request`. `prepare_call` builds `dump_headers` by running `prepare_headers` over the **masked** url, headers and `masked_resolved` body, so the dump's `Content-Length` describes the dump itself and a stored dump leaks neither the secret nor its length; the wire request keeps its own `Content-Length` from `call.body.len()`. The masked dump is the only version stored, so a safe value never lands in SQLite. `load_request_values` runs the keyring reads in `spawn_blocking`; a request with no template skips it entirely, and a request whose URL cannot be parsed because of a host or port template fails there — before any keyring read — with the same `unresolved-template:` reason.
- A substituted value is checked **after** resolution: `check_resolved_value` rejects any ASCII control character other than HTAB in a resolved header value or multipart field value with `invalid-value:<field>=<glyph>`, using `describe_control_character` — the same `␍`/`␊`/`U+XXXX` glyphs as `utils/validation/rules.ts::describeCharacter`. The client cannot catch this because the cell holds the template text, not the value behind it, and `http::HeaderValue` would otherwise answer an unmapped text.
- No recursion: `substitute` writes the value into the text and continues after it, so a secret containing `{{other}}` is sent as literal text.

## B6. Tolerant XML/JSON formatting and file processing

### Tolerant XML/JSON formatting

Invalid markup and invalid JSON are formatted, not rejected. Both layers run the strict path first and fall back to a byte-preserving re-indent, and the client and Rust outputs are kept identical:

```ts
// src/lib/utils/formatters.ts
type XmlVirtual = { kind: 'text'; text: string; verbatim?: boolean }
	| { kind: 'raw'; text: string; block: boolean }
	| { kind: 'element'; name: string; attrs: string; children: XmlVirtual[] };
toVirtualNode(node: Node): XmlVirtual | null;   // strict DOM → virtual tree
serializeVirtual(node, depth, pad, block): string; // one serializer for both paths
tokenizeXml(markup): XmlToken[];                // never validates, never throws
buildTolerantTree(tokens): XmlVirtual[];
prettyJsonTolerant(source, indent): string;     // structural JSON pretty printer
```

```rust
// src-tauri/src/processor.rs
format_xml_tolerant(source: &str, indent: usize) -> Option<String>;
format_json_tolerant(source: &str, indent: usize) -> Option<String>;
json_shape_score(source: &str) -> usize;                          // mirrors jsonShapeScore
json_tolerant_candidate(candidates: &[String]) -> Option<&String>; // mirrors jsonTolerantCandidate
```

- Strict XML is `DOMParser`; when it reports `parsererror`, every candidate (`source`, plus `decodeXmlEntities(source)` when unescaping is on) is tokenized and the one with the most markup tokens becomes the tolerant tree. `buildTolerantTree` drops unmatched closing tags from the stack (unclosed elements close where their parent does, so they serialize as `<a/>`) and keeps a stray `</x>` as a literal content line.
- Tolerant text nodes carry `verbatim: true` and are emitted trimmed but **not** re-escaped: the strict path still escapes `'` to `&apos;`, the tolerant one must not double-escape `&lt;`/`&amp;` that are already entity text in the source.
- Tolerant JSON runs on the body after any loose content: `splitJsonJunk` (client) and `split_json_junk` (Rust) put junk before the first `{`/`[` on its own line and format the body strictly when it parses; junk containing `<` is refused so HTML bodies still report an error, and junk plus a bracket body with no quoted string is refused too, so prose like `Error occurred in {module}` is not treated as JSON. The body itself is scanned by `prettyJsonTolerant`/`format_json_tolerant`: strings are copied verbatim (including their escapes), `{[`/`}`/`]`/`,` break lines with depth, `:` becomes `: `, collapsed whitespace outside strings becomes one space, real newlines start a new line, and nothing is invented for unclosed brackets. `jsonShapeScore`/`jsonTolerantCandidate` (client) and `json_shape_score`/`json_tolerant_candidate` (Rust) pick the unescape candidate with the most structural characters as the layout source, and the strict pass runs over every candidate before any tolerant layout. Both sides use the same order and the same `>=` tie rule, so the browser and `process_large_file` produce identical output whenever the candidates decode the same way; see the pitfall below for the malformed-entity difference.
- Both paths still throw when there is no structure at all — plain `hello world`, or an HTML body in JSON mode — so `formatter.invalid` and the REST format/download guards keep working for content that genuinely cannot be formatted.
- `write_xml_pretty` validates the document shape while streaming (one root, no non-whitespace text at depth 0, balanced start/end names) because `quick-xml` accepts junk before the declaration and multiple roots that `DOMParser` rejects. Rejecting there is what routes both `format_xml_content` and `stream_xml_pretty` to the tolerant path.

### File processing

- `process_large_file` is async and runs `process_file` in `spawn_blocking`.
- `write_temp` writes a temporary `.<name>.<pid>.tmp` next to the destination, then copies it to the final path and deletes the temp file.
- XML: streaming `Reader`/`Writer::new_with_indent`, preserving declarations; text is trimmed and escaped. Whitespace-only text nodes are dropped. A document that fails the shape check (junk outside the root, a second root, an unclosed or unmatched tag) is re-read and re-indented by `format_xml_tolerant`.
- JSON: parsed into `serde_json::Value` and pretty-serialized with a custom 2/3/4-space `PrettyFormatter`; when parsing fails and the text looks like JSON, `format_json_tolerant` re-indents it instead.
- Fast streaming paths are used only when `do_format = true` and `do_unescape = false`. With unescaping enabled, or when streaming cannot parse the file, the whole file is read into memory and formatted through `process_content`.
- Escape mode reads the whole file and writes escaped content; the XML/JSON formatter UI currently passes `do_escape: false`.
- Input with no markup and no JSON structure returns a user-facing error string; temp files are cleaned up. Malformed markup/JSON is no longer an error — see “Tolerant XML/JSON formatting”.
- The frontend defaults the output path to `<name>.formatted.<ext>`.
- Browser mode has no backend file processing: selecting a file loads it into the left editor and formatting stays client-side.

## B7. Share backend

- `http_server::start(store)` binds `0.0.0.0:3030` once at app setup and stores `ShareServerState` in Tauri state. `lib.rs` builds `share::ShareStore::new(database.clone())`, manages it, and hands a clone to the router, so the command path and the HTTP path read the same memory map and the same connection. `restart_share_server` stops the old listener, rebinds (which purges expired rows again), and returns the fresh status.
- The router is not read-only anymore: `GET /health`, `GET /api/uploads/{uuid}`, `GET /api/uploads/{uuid}/raw` and `DELETE /api/uploads/{uuid}` — 204 when a row or a memory entry was dropped, 404 for an unknown or malformed id, 500 on a database error. Creating uploads still happens only through Tauri commands; there is no POST route.
- There is no token anywhere: `build_deep_link`/`parse_deep_link` carry only `server` and `id`, so the link is the whole credential and whoever holds it may also delete the payload (README «Share»). `parse_deep_link` ignores unknown query keys, so a stale link with a `token=` param still opens. Do not reintroduce a secret without redesigning the delete path and the viewer.
- Retention lives in `share.rs`: `Retention { Memory, Days(u32), Always }` and `parse_retention` for the codes `none | 1d | 3d | 7d | always`. `Memory` never touches SQLite — the payload goes into `MemoryUploads` (`MAX_MEMORY_UPLOADS = 24`, evicted by a monotonic sequence, oldest first) with `stored: false` and `created_at` from `db::now_timestamp`, so its link dies with the app. `Days(n)` stores `expires_at` from `db::expiry_timestamp` (`datetime('now', '+N days')`), `Always` stores NULL.
- Expiry is computed in SQL, not in Rust — no chrono dependency. `db::read_shared_upload` filters `expires_at <= datetime('now')` on read, and `db::purge_expired_uploads` runs from `insert_shared_upload`, `ShareStore::find` and `bind_and_serve`. There is no timer; a row that ran out simply stops answering requests and is dropped by the next read, write or server start.
- `ShareStore { db, memory }` is the router state: `find` prefers a memory entry over a row, `delete` removes a memory entry or a row and answers `false` when neither existed, `purge_expired` keeps the database clean. `db::delete_shared_upload` deliberately has no expiry filter, so deleting a row that is already past its expiry still succeeds and erases the row.
- Frontend retention: `services/share.ts` owns `ShareRetention`, `RETENTION_OPTIONS`, `DEFAULT_RETENTION` (`'none'`: an upload is memory-only until the user picks a lifetime, and `normalizeRetention` folds a missing or unknown value back to it), and `loadRetention`/`saveRetention` on setting key `share.retention`; `/share` preselects the stored value (the select is built in the script, never with `$t()` inside a template literal) and passes the code to both upload commands. A successful upload switches to the `Ссылка` tab, which is rendered only while `result` exists and holds the link field, the copy button and the retention/expiry/memory hint; the link block must stay inside that tab, not below the cards, because below the cards it fell out of view behind the fold. `/view` deletes through `deleteSharedUpload` with an in-place two-step confirm (`confirmingDelete`) and then shows the `deleted` state — no `window.confirm` and no floating `role="menu"`, which `npm run check` reports as an a11y warning.
- `normalize_server` accepts only `http://` with port `3030` and loopback or RFC 1918/LAN IPv4 hosts; `normalize_id` accepts only UUID v4. Public or wrong-port hosts are rejected, so deep links cannot point at arbitrary servers.
- Upload limit is 50 MB for both file and content paths; file uploads read the whole file in `spawn_blocking`.
- `build_deep_link`/`parse_deep_link` use scheme `webdev-useful-tools://view?server=...&id=...`; `install_deep_link_handler` stores the target in `PendingDeepLink` and emits `share:deep-link`. The frontend consumes the pending target on mount and navigates to `/view` through `buildViewerUrl`.
- Frontend share pages must gate uploads on `ShareServerStatus.running`; the Share UI shows a Retry button that calls `restart_share_server`.
- `reqwest` is used with `default-features = false, features = ["json", "rustls", "gzip"]`. REST requests support HTTP and HTTPS, automatic gzip decompression, a 120-second timeout, and up to 10 redirects. `src-tauri/tests/http_client.rs` still guards the plain-HTTP client path.

## B8. Updater backend and release pipeline

- `tauri.conf.json > plugins.updater` holds the minisign `pubkey` inline, the single endpoint `https://github.com/DimetriusJonson/dev_tools_svelte/releases/latest/download/latest.json`, `requireSignedVersion: true`, and `windows.installMode: "passive"` (valid: `passive | quiet | basicUi`). `bundle.createUpdaterArtifacts: true` makes `tauri build` emit `<artifact>.sig` and `latest.json`; the private key lives in `~/.tauri/webdev-useful-tools.key` (no password) and is never committed — builds need `TAURI_SIGNING_PRIVATE_KEY`.
- `tauri_plugin_updater::Builder::new().build()` is registered in `lib.rs` (the builder reads the config above through `api.config()`); `build()` is the only method — there is no `init()`. Capability `updater:default` is in `capabilities/default.json`; `tauri-plugin-process` is deliberately not a dependency, restart goes through `update.rs::restart_app`, which calls `AppHandle::request_restart()` so `RunEvent::ExitRequested`/`Exit` still run and stop the share server. `#[tauri::command]` items must live in a submodule and be listed as `update::restart_app`: defining a `pub` command in the crate root and listing it bare in `generate_handler!` collides on `__cmd__*` macros.
- `src/lib/services/updater.ts` wraps the plugin (`check` with a 20 s timeout, `downloadAndInstall` with 300 s, `close`) and invokes `restart_app`; it is a desktop-only service (`isUpdaterSupported()` is `isTauriRuntime()`), so the browser build never imports the plugin.
- `src/lib/stores/update.ts` owns the flow shared by the navbar button and `UpdateBanner.svelte`: one `checkForUpdates({ manual })` feeds both, re-entry is refused while `checking | downloading | installing` and while a finished update is waiting in `ready`. The announced `Update` handle is kept in a module variable and released with `closeUpdate()` whenever the banner is dismissed or replaced — dropping it leaks a temp download.
- Startup checks are silent (`STARTUP_UPDATE_DELAY_MS = 1200` after hydration): they only raise the banner and log to the console. Manual checks always answer with a toast. `classifyUpdateFailure` groups plugin text into `unavailable` (no endpoints, non-HTTPS endpoint, unsupported OS/arch) → error toast, `notFound` (release JSON unfetchable, or no entry for this platform/fallback platform) → info toast with no banner, and `failed` → red banner with the reason. Match the plugin's own wording from `plugins/updater/src/error.rs`: `Could not fetch a valid release JSON from the remote`, `the platform \`…\` was not found in the response \`platforms\` object`, `None of the fallback platforms … were found in the response \`platforms\` object`.
- `installUpdate()` never calls `restartApplication()`: the installer owns relaunch. On Windows `downloadAndInstall` exits the process before launching `msiexec /passive`, so the promise never resolves and the banner stays on "installing" with the Windows hint. Outside Windows the bundle is replaced in place and the banner's `ready` phase offers a manual Restart button that calls `restart_app`.
- "Not now" persists exactly the announced version in `app_settings.update.dismissedVersion`; `isDismissedVersion` is exact-match only, so a newer release is reported again. A manual check ignores the dismissal.
- `.github/workflows/release.yml` is what puts `latest.json` behind that endpoint. A `v<version>` tag push runs `preflight` (frontend tests, `svelte-check`, `cargo test`, the three manifests declaring one version, tag == app version, a `## [<version>]` section in **both** `CHANGELOG.md` and `CHANGELOG.en.md`, the two files listing the same set of version headings — that check also runs on a `main` push, before any tag — `TAURI_SIGNING_PRIVATE_KEY` non-empty) and then four `tauri-apps/tauri-action@v1` jobs into one draft release with `tagName: v__VERSION__`. `strategy.max-parallel: 1` is load-bearing: the action reads the `latest.json` already attached to the release and merges its own platform entry, so two jobs uploading it concurrently overwrite each other and clients on the lost OS answer "not found". Do not parallelize this matrix or switch it to a plain `os` matrix.
- Release notes are bilingual and come from two files: the `## [<version>]` section of `CHANGELOG.en.md` and of `CHANGELOG.md`. `preflight` extracts both with `awk` into the `notes_en` / `notes_ru` outputs (and `body` = `## English` + English section + `## Русский` + Russian section, which `build` passes to `tauri-action` as `releaseBody`), so the GitHub release page carries both languages. `publish` PATCHes that bilingual body onto the draft through `gh api -F body=@notes.md`. There is no static install-instruction text any more: the release page, the update banner and the changelogs are one text. Cutting a release therefore means: bump the three manifests, add the version section to **both** changelogs, commit, tag, push.
- `latest.json > notes` stays the **English** section — the fallback for clients that predate `notes_i18n` — and `notes_i18n.en` / `notes_i18n.ru` carry both languages. `tauri-action` only ever writes `notes`, so the `manifest` job patches the manifest while the release is still a draft: it downloads the `latest.json` asset, sets `notes = <English section>` and `notes_i18n = { en, ru }`, deletes the old asset (`DELETE /releases/assets/{id}`) and re-uploads the patched file (`POST /releases/{id}/assets?name=latest.json`). `gh release upload` cannot be used there because a draft is not resolvable by tag. The job then refuses a manifest whose `notes` is empty, whose `notes_i18n.en` differs from `notes`, or whose `notes_i18n.ru` is empty. Do not put an i18n key in either field — it is Markdown for humans.
- The client reads `notes_i18n` through `Update.rawJson` (the plugin's `Update` struct ignores unknown manifest fields but keeps the full JSON), normalizes it with `utils/update.ts::normalizeUpdateNotes` — only non-empty string entries survive, arrays/strings/null answer `null` — and renders it with `localizedUpdateNotes(notesI18n, notes, locale)`: active locale → `en` → `notes`. `UpdateState.notesI18n` is page/store state only; a manifest without `notes_i18n` (any release cut before this change) keeps showing `notes`.
- Bundle targets are pinned per job instead of inheriting `targets: "all"`: `deb`+`appimage` on Linux (GitHub's Ubuntu runner has no `rpmbuild`, so the rpm target would fail the build), `msi` only on Windows (so the manifest points at the MSI that `plugins.updater.windows.installMode: "passive"` hands to `msiexec`, and `updaterJsonPreferNsis: false` cannot pick a nonexistent NSIS), `app`+`dmg` with `macOS.signingIdentity: "-"` on both Apple targets (there is no Apple certificate; arm64 refuses to run an unsigned bundle at all). `args` carries `--config` as single-quoted JSON because the action shell-tokenizes `args` (`string-argv`) and would drop bare double quotes; the token reaches `tauri build` through `execa` as one argv item.
- The action only writes `latest.json` when a `.sig` exists — otherwise it logs "Signature not found for the updater JSON. Skipping upload...", i.e. a missing secret yields a release that looks fine and updates nothing. That is why the key is asserted in `preflight` rather than discovered at upload time. `releaseBody` (the bilingual body, passed from `preflight`) is what the action writes into `latest.json > notes` as the English-only fallback until the `manifest` job rewrites it; the `manifest` job refuses a run whose `latest.json` has empty `notes`, empty `notes_i18n.ru`, or `notes_i18n.en` differing from `notes`. Do not put an i18n key there — it is Markdown for humans.
- Builds upload to a **draft** so a release never becomes "latest" while only some platforms are on it. `manifest` then asserts the version equals the tag, all four entries (`windows-x86_64`, `linux-x86_64`, `darwin-x86_64`, `darwin-aarch64`) have a signature and an `api.github.com` asset URL, and the assets themselves exist (`.msi`, `.AppImage`, `.deb`, two `.app.tar.gz`, two `.dmg`, at least four `.sig`), and exports the release id as a job output. `publish` patches that id twice — `draft=false`, then `make_latest=true` — and re-reads `releases/latest/download/latest.json` without credentials to prove the endpoint answers, including that the published manifest carries `notes_i18n.en`/`notes_i18n.ru`. Dropping either job leaves the app permanently on "no update found"; re-running an already published tag fails on purpose because `releaseDraft: true` refuses a published release with the same tag.

## B9. Desktop integration

- `tauri-plugin-single-instance` (with the `deep-link` feature) focuses and unminimizes `main` when a second instance starts.
- `tauri-plugin-deep-link` registers `webdev-useful-tools://` from `tauri.conf.json > plugins.deep-link.desktop`; the frontend does not call its JS API, so no extra capability entry is required.
- Tray menu IDs `open` and `quit` map to `TrayAction::Open` / `Quit`; unknown IDs are ignored.
- Closing the `main` window prevents close and hides it to the tray. Quit exits the process.
- Window title `<localized app.title> <version>` from `package.json`, set by the frontend via `setTitle`; `tauri.conf.json > app > windows > title` is only the initial value. 1440×920, minimum 1100×700.
- Capabilities in `src-tauri/capabilities/default.json`: `core:default`, `core:window:allow-set-title`, `dialog:default`, `dialog:allow-open`, `dialog:allow-save`, `clipboard-manager:allow-read-text`, `updater:default`.
- Clipboard reads go through `tauri-plugin-clipboard-manager` in Tauri. Do not call `navigator.clipboard.readText()` directly from pages: WebView2/WKWebView reject it with a permissions error. In browser mode `utils/clipboard.ts` falls back to `navigator.clipboard` and requires a secure context.
- Custom icon source is `src-tauri/icon-source.png`; SVG companion is `src-tauri/icons/app-icon.svg`. Regenerate the bundle with `npx tauri icon src-tauri/icon-source.png` when the icon changes.

## B10. Known Backend Pitfalls & Invariants

- Use `serde_json`'s `preserve_order` feature to keep JSON key order stable.
- XML text must be escaped after entity decoding; `quick-xml` `BytesText::from_escaped` expects already-escaped text. Existing tests assert `&apos;` output. That rule applies to the strict path only: the tolerant re-indent path emits source text verbatim, because re-escaping text that already contains entities double-escapes it.
- Malformed markup and malformed JSON are formatted, not rejected (`formatters.ts`, `processor.rs`). Keep the strict path first, keep the tolerant path free of invented closers or brackets, and keep the client and Rust implementations in step; do not widen the "no structure at all" throw into a generic catch-all success, or plain-text REST responses would stop reporting errors.
- Tolerant JSON candidate selection must stay mirrored in `formatters.ts` and `processor.rs`: every candidate gets the strict pass first, then the best-scoring candidate becomes the layout source, with `>=` so a later tie wins. The case that pins the rule is `formatJsonText('{&quot;a}', 2, true)` -> `{\n  "a}` (and the same input through `process_content`): the decoded candidate must win over the entity-text source. `formatters.test.ts` and `processor.rs` test both sides, so change the two together.
- Entity decoding is not identical for malformed entities: `quick-xml` `escape::unescape` refuses the whole string, so `decode_entities` returns the source unchanged, while `decodeXmlEntities` in the browser decodes entity by entity and leaves unknown names as text. For `{&quot;&bad;}` with unescape on, the browser re-indents the decoded candidate `{"&bad;}` while `process_content` re-indents the undecoded source, so full parity only holds for input whose entities all decode identically. Keep candidate-selection tests on decodable entities so they test the scoring rule, not this decode difference.
- `quick-xml` `GeneralRef` events need explicit handling; do not silently drop character references.
- Resizer sizes live in one `layout_state` table rather than in new columns of `rest_requests`/`wsdl_operation_state`: the same two commands serve a global page key and a per-entity key, so adding a resizer never changes a command signature. Keep the clamp on **read** (`layout.rs::read_layout_size`, `services/layout.ts`): clamping on write would let a narrow window silently rewrite a size the user chose on a bigger screen.
- Pane sizes reach SQLite as **integers**. A drag position comes from `getBoundingClientRect`, so a browser zoom or a fractional device-pixel ratio produces `678.6`, and `save_layout`'s `i64` argument answers `invalid type: floating point` — the whole call is lost, not just that axis. Round inside each page's `clamp*`, so the CSS size and the stored size are the same number, and keep `services/layout.ts::whole` as the backstop for any caller; a non-finite size becomes `null` rather than a rejected invoke.
- The per-entity key prefixes must stay identical in `services/layout.ts` and `layout.rs`, because the cascade deletes build the key in SQL: `rest/db.rs::remove_request` deletes `rest-request:<id>`, and `wsdl/store/persist.rs::remove_file` deletes `wsdl-operation:<id>` through `SELECT 'wsdl-operation:' || o.id` **while the operation tree still exists** — moving that statement after the tree delete would leave the rows behind. `remove_tree` (the re-import path) deliberately keeps them, exactly like the operation state: ids are name-derived, so a re-import reuses them.
- Do not add `tauri-plugin-sql`; use the existing `rusqlite` backend.
- Do not put theme/locale into SQLite without updating the persistence contract and the client contract in `AGENTS.frontend.md`.
- Share deep links must keep `normalize_server` LAN-only and pinned to port 3030; do not widen it to public hosts.
- Share has no credential other than the id: `DELETE /api/uploads/{id}` is open to whoever can reach the port, which is the product decision behind the viewer's delete button (README «Share»). Do not "fix" it by adding a token to the link without also changing `build_deep_link`/`parse_deep_link`, `buildViewerUrl`, the viewer UI and the README contract.
- Keep retention parsing strict: `parse_retention` knows exactly the five codes in `services/share.ts::RETENTION_OPTIONS`, and an unknown one is an error rather than a silent fallback to a stored lifetime — the client's own default is `none`, so a value nobody chose never becomes a database row. Adding an option means changing both lists and both `en`/`ru` labels (`share.retention.<code>`).
- Memory-only uploads are process-scoped and capped at `MAX_MEMORY_UPLOADS`, evicting the oldest: their link dies with the app and can disappear while the app still runs. Never write a `Retention::Memory` payload to `shared_uploads`, and keep `stored: false` so the UI and the viewer say "only in memory" instead of promising a date.
- Compute expiry only through SQLite (`expiry_timestamp`/`now_timestamp`, `expires_at <= datetime('now')`). Do not add chrono or compare Rust strings against `CURRENT_TIMESTAMP` by hand: the two formats must stay identical or the purge silently keeps or drops the wrong rows.
- `read_shared_upload` hides expired rows but does not delete them; only `purge_expired_uploads` (from `insert_shared_upload`, `ShareStore::find` and `bind_and_serve`) erases them, and `db::delete_shared_upload` has no expiry filter so an explicitly deleted row always goes. Do not add `AND expires_at > now` to the delete — it would answer 404 while leaving the payload in the database.
- Keep `invoke` argument names snake_case to match the Rust command signatures.
- The open-tab codes are stored per request, not per session: `rest_requests.request_tab`/`multipart_tab`/`response_tab` and the localStorage record are the only source of truth for which tabs a request reopens with. The three tab lists must stay identical in `utils/http/types.ts` (`REQUEST_TABS`, `MULTIPART_TABS`, `RESPONSE_TABS`) and in the Rust normalizers (`normalize_request_tab`, `normalize_multipart_tab`, `normalize_response_tab`); adding a tab to a panel without adding its code to both lists makes the panel fall back to the first tab and silently loses the user's choice.
- New Tauri APIs may require capability updates; check `capabilities/default.json`.
- REST command functions are Rust `cmd_*` wrappers with `#[tauri::command(rename = "...", rename_all = "snake_case")]` because the DB helpers already use the public names. Keep the invoke names unchanged when adding commands.
- Validation must follow the wire format, not the UI text: query hints read the raw query segments (`validateQueryUrl`) because table rows are re-encoded by `buildQuery`, and form rows only reject control characters because `encodeForm` escapes the rest. Validating decoded query rows would flag perfectly good URLs (`a%20b` decodes to `a b`), and validating form values against RFC 3986 would reject input the client encodes correctly. A `{{ name }}` template is exempt in a cookie value and in a query value for the same reason — the backend substitutes it, so the braces and the spaces of its spelling never reach the wire — but the exemption must stay **value-only**: a template in a cookie name, a query parameter name or a header name is a place `rest.rs` refuses with `unresolved-template:`, so its braces stay a violation.
- Do not let a row's name become optional in the UI: `write_headers`/`write_form` drop blank-name rows and `parseCookies` must keep name-less pairs. Dropping the value instead of keeping `=value` would delete what the user typed the moment they cleared the name; keep `validatePropertyField` silent on blank text so typing a long value before the name is not flagged, and use `validateRowName`/`validateRequest` for the mandatory-name rule.
- Form-encode rows are the only source of truth for `application/x-www-form-urlencoded` bodies and live in `rest_request_form`. Do not serialize them into `rest_requests.body`, and do not parse the text buffer into rows or overwrite the buffer when switching body tabs. `prepare_call` calls `resolve_body`, so the table wins whenever `body_type = 'form'`; the client uses `resolveRequestBody` for the raw preview and cURL export, and `execute_rest_request`/`download_rest_response` receive `form` alongside `body`.
- Multipart works the same way for `body_type = 'multipart'`: `rest_request_multipart` (Fields) and `rest_request_files` (Files) are the only source of truth, the text buffer and the Form-encode table stay untouched, and `execute_rest_request`/`download_rest_response` receive `multipart` and `files` alongside `body`.
- `reqwest` is built with `default-features = false`, so `reqwest::multipart` does not exist. Keep the hand-written `encode_multipart` that assembles the body as `Vec<u8>` and pass it through `builder.body(...)`; do not "simplify" it by enabling reqwest's multipart feature. Files are read with `std::fs`, so no Tauri `fs` capability is needed and none should be added.
- `prepare_call` always generates a fresh `Uuid::new_v4()` boundary, so a Rust test cannot compare a produced wire body against a fixed-boundary length or bytes: read the boundary back out of the `content-type` header (`value.to_str()` — headers are `(String, HeaderValue)`) and assert the framing with that.
- Part media types are deliberately **not** mirrored: the browser uses the `MEDIA_TYPES` table, Rust uses `mime_guess::from_path(..).first_raw()` — note `first_guess()` does not exist on `MimeGuess` — and both fall back to `application/octet-stream`. Do not add cross-platform media-type parity tests.
- The Raw response dump is built by `utils/http/raw-dump.ts::buildRawResponse` over the received bytes, so formatting the `Response` tab must never change it, and its first line comes from `RestResponse.status_line` / `rest_requests.response_status_line` — not from `status` + `status_text`, which together cannot name the protocol version. Keep the two producers of that line in step: `rest.rs::build_status_line` reads `response.version()` **before** the body is consumed (`Version` has no `Display`; `{version:?}` prints `HTTP/1.1`/`HTTP/2.0`) and drops the reason phrase for a code `canonical_reason` never named, while the browser fallback prints `HTTP/1.1 <status> <statusText>` because `fetch` exposes no version. `buildRawResponse` skips a blank status line rather than inventing one, which is what lets a response stored before the column exist show its body and headers. `/wsdl` reuses that same builder and adds `utils/wsdl.ts::formatRawResponseDump` on top: it formats the payload with `formatContent('xml', …)` and rebuilds the dump around the original status line and header rows, so the framing is never parsed or rewritten. Keep it that way — formatting the dump text itself would let a body that happens to look like `Name: value` become a header.
- Response language detection is mirrored: `utils/http/content-type.ts::detectLanguageFromContentType`/`detectLanguageFromHeaders` and `rest.rs::language_for_content_type`/`language_for_body`. Any subtype that contains `html` is HTML and is matched **before** XML, so `application/xhtml+xml` never lands on the XML language, and a header-less body is HTML when it carries `<html` or starts with `<!doctype html` (case-insensitive) — everything else that starts with `<` stays XML. `/rest` and `/wsdl` hand that language straight to `CodeMirrorEditor`, so an HTML answer is highlighted as markup. `/rest`'s two `Raw` dump tabs deliberately stay `language="text"` because they show the bytes as received; `/wsdl`'s response `Raw` tab is an exception — it renders as XML when the answer is XML, because the whole exchange is shown there and the tab also offers `Format` for that payload — and so is `/wsdl`'s request `Raw` tab: `rawRequestLanguage` is `xml` whenever the dump carries markup and `text` for an empty one, because its payload is always the SOAP envelope while the request line and the header block above it stay plain text content of the XML document. Neither exception adds `Format` to `/rest`'s dumps: only the WSDL response `Raw` tab has that button. Share's viewer mapping (`share.rs::language_for`) is a separate rule that offers only xml/json/text — giving it HTML means changing that page's language select and its README contract, not just this function.
- Keep REST execution on the Rust backend for desktop to avoid CORS. The browser `fetch` fallback is best-effort and may be blocked by CORS or forbidden headers.
- Keep the updater endpoint HTTPS-only and signed: `requireSignedVersion` is on, so a release whose minisign signature has no version in its trusted comment is rejected — re-sign old releases with a CLI that records the version instead of relaxing the flag. Do not commit the private key, and do not paste it into `tauri.conf.json`; only the `pubkey` belongs there.
- Never auto-restart after `downloadAndInstall`. On Windows the plugin kills the process to hand over to `msiexec`, so a restart call there is dead code at best, and on macOS/Linux the user decides when to leave the app. Keep `restart_app` wired to the banner's Restart button only.
- Release notes need a `## [<version>]` section in **both** `CHANGELOG.md` and `CHANGELOG.en.md`, and the two files must list the same version headings in the same order — `preflight` fails the run otherwise, and the heading-set check also runs on a `main` push so a drift is caught long before a tag. A release cut with only one of the two files answers a missing-section error rather than publishing a half-translated release.
- `latest.json > notes` must stay equal to `notes_i18n.en` (the English section): it is the only text a client that predates `notes_i18n` can show, so making it Russian would silently switch every old install to Russian. Keep the `manifest` job's assertion of that equality. Never write `notes_i18n` into SQLite or any localStorage key — it lives only in the in-memory `UpdateState`, and never add a Rust command to read it: the plugin already hands the whole manifest through `Update.rawJson`, and unknown manifest fields are ignored by the plugin's deserializer, so a manifest without `notes_i18n` keeps working.
- The publish job addresses the release by the **id** the manifest job exported, never by tag: `GET /repos/{owner}/{repo}/releases/tags/{tag}` and therefore `gh release edit <tag>` return published releases only, so pointing them at the draft answers "release not found" and the release stays a draft forever — which is what failed run 4 of `v0.1.0` after all four builds had already attached signed bundles. `tauri-action` finds its own draft through the release list, so a re-run for the same tag reuses that draft and re-uploads the assets instead of duplicating the release. `make_latest` goes in a separate PATCH after `draft=false`, because GitHub refuses to mark a draft or a prerelease as latest. Send it with `-f` (raw string), not `-F`: the API declares `make_latest` a string enum (`true|false|legacy`), and `gh release edit --latest` formats it as a string too — a JSON boolean is the wrong type. Publishing itself already defaults `make_latest` to `true`, so the explicit call only pins the intent.
- WSDL parsing matches resolved namespace URIs, never prefixes, and it never validates: a document that is not WSDL 1.1 answers `not-wsdl:` or `wsdl2:`, and a document with no SOAP operation answers `no-operations:` — all before anything is written to SQLite. Do not widen the parser to WSDL 2.0's `service/endpoint/interface` model; the plan keeps it out of scope.
- Import warnings must not become errors. A missing `soap:address`, a binding without a `portType`, an unresolvable or recursive XSD type and a template that hits `MAX_TEMPLATE_DEPTH`/`MAX_TEMPLATE_ELEMENTS` all produce a successful import plus a warning code. Adding a new code means adding it to `WARNING_KEYS` in `utils/wsdl.ts` **and** to both `en` and `ru` dictionaries, or `describeWarningText` falls through to `wsdl.warning.unknownType` with the raw code as the detail.
- Keep the locked-header rules identical in `utils/wsdl.ts` and `wsdl/store.rs` (`soapActionForCall`/`soap_action_for_call` quote once, `editableForSave`/`editable_for_save` drop a user row whose name matches a mandatory one case-insensitively, mandatory rows come first in the merged list). Because the rows are recomputed on every read and write, a stored `Content-Type`/`SOAPAction` must never reach the wire twice; do not persist locked rows and do not let the UI edit them.
- `wsdl_operation_state` is lazy: nothing exists for an operation until `get_wsdl_operation` opens it, so a page must not assume a state row when listing files, and `save_wsdl_operation_state` must be given the operation id the detail was loaded for — `operation_keys` answers `not-found:` for an operation removed by a re-import or a delete.
- Re-import semantics are the reason ids are name-derived: do not switch `service_id`/`operation_id` to `Uuid::new_v4()`, or every re-import of the same URL would orphan the saved bodies, chosen endpoints and headers. `kept_endpoint_ids` likewise must keep matching on (operation, URL, SOAP version) or a stored `endpoint_id` silently falls back to `''` and the endpoint select resets.
- The file menu's «Обновить» reads `count_wsdl_edited_templates` **before** anything is fetched, which is what makes «Отмена» leave the network and SQLite untouched; moving that count after `fetch_wsdl` would turn the cancel into a no-op that has already re-imported. `runRefresh` also `flushState`s a dirty body before the re-import — «Нет» means "keep what I wrote", so text typed within the last 450 ms must reach the store before the operation is re-read. Keep the reset all-or-nothing per file: resetting only the operations the count flagged would leave some bodies written against the old schema and others regenerated from the new one in the same file.
- `''` project id is NULL in `wsdl_files` and only `project_id IS ?1` compares it; `UNIQUE(project_id, source_url)` does not dedupe that bucket, so the duplicate check must stay in `find_file` rather than relying on the constraint.
- `cancel_wsdl_fetch` and `cancel_rest_request` are different channels: cancelling an import does not stop a running SOAP call and vice versa. `cancel_wsdl_fetch` queues a cancellation when no import runs, which the next import consumes and answers `cancelled` without touching the network — clear it on every exit path, or a later import fails for a stale reason.
- The WSDL request-template generator is a starting point, not a validator: it never rejects the user's body, and it never invents closing tags. Keep `depth-limit`/`element-limit` as warnings rather than raising, and keep the truncation comment legible.
- Template comment markers never nest: a note line goes through `xsd.rs::note` and a SoapUI marker through `xsd.rs::marker` (tight `<!--Optional-->` spelling, so a marker inside a commented `choice` branch is re-emitted tight rather than as `<!-- Optional: -->`), and `comment_block` flattens an already-commented line through `comment_text`/`comment_body` instead of wrapping it again, while keeping the line's own leading indentation so an uncommented block nests the way the schema does. `is_marker` recognises only the tight spelling — `<!---->` is an empty comment, not a marker — and a line whose body ends up empty produces no comment at all. Do not add a wrapper that emits `<!-- ` around a comment (`<!-- <!-- x --> -->` is not XML, and `soften` turns the inner markers into the unreadable `<!- - … - ->`), and do not print a comment with a bare `format!("{pad}<!-- … -->")` — an XSD name containing `--` would break it.
- A derived type must contribute both halves of the derivation: keep `xsd.rs::derivation` returning `Derivation { base, attributes, content }` and keep `complex()` ordering the inherited fields before the added ones. Following only `base` is the bug this replaced — the `RequestWith…`/`ResponseWith…` wrappers of a real WSDL then lose the body element they declare over their base, and no import warning says so. `Definition.text` is copied at three places (`expand_element`, the definition a resolved reference returns, and the `head` field of `body_template`); dropping it at any hop prints an empty tag for a `simpleContent` type that has attributes, and `Definition::leaf` keeps `text: false` on purpose because a leaf always prints `PLACEHOLDER`.
- A secure value must never reach SQLite, `rest_requests.raw_request`, or `localStorage`: the raw dump is built from `VarValues.masked`, including its headers, and the variables list answers `value: null` for a secure row. Do not "simplify" `prepare_call` by dumping the real body or by reusing the prepared (real) headers for the dump — the dump's `Content-Length` must describe the masked body, otherwise a stored dump leaks the secret's length. Do not store the revealed secret anywhere but in the page-local `revealed` map. Server responses are not masked — that is a documented limitation, not a bug to fix by scrubbing response bodies.
- Keep the scanner mirrored in `utils/vars.ts` and `vars.rs`: `{{ a b }}` and `{{1}}` are **not** templates, whitespace inside the braces is trimmed, and the name is lowercased before lookup, so a client that scans differently would either send a request the backend rejects or block a request the backend happily substitutes. `substitute` must keep the `{{a{{b}}}}` → `{{av}}` behavior pinned in `vars.rs` — a recursive or greedy scanner breaks it.
- Substitution covers only query **values**, header **values**, the body, Form-encode values and multipart field values, and only for the body the selected tab sends: `substitute_body` returns the buffer untouched when `body_type` is `form` or `multipart`, and `reject_unsupported_templates` checks part names and file rows only in that same tab. A template in a URL path, a query name, a header name, or a multipart part name/path of the active tab is rejected with `unresolved-template:` rather than sent verbatim; widening the substituted places means changing `reject_unsupported_templates`, `substitute_url`, `substitute_body`, and the README contract together. `utils/vars.ts::templateTexts` mirrors that list — it scans the raw URL once through `decodedBraces` (host, port, path, parameter names and values), the header names, and the multipart part names and file rows (`name`, `path`, `filename`) of the multipart tab — so the export guards see the same request the backend refuses. Scanning the buffer unconditionally, or checking file rows for every body type, blocks a request the desktop would happily send.
- `substitute_url` rebuilds the query from the **raw** segments, so a pair whose value did not change keeps the spelling the user typed: `keep=a%20b` stays `keep=a%20b`, a bare flag gains no `=`, and an empty pair survives. Only a value that a template actually rewrote goes through `form_encode` (a space becomes `+`, everything non-alphanumeric is percent-escaped with uppercase hex), which is what `query_pairs_mut` would have produced for it. Do not switch back to `query_pairs_mut`, which re-encodes **every** value and silently rewrites untouched pairs, and do not re-encode an unchanged segment — the tests pin `debug&a=1&&keep=a%20b&x=%7B%7Bq%7D%7D&y=%5E` → `debug&a=1&&keep=a%20b&x=v&y=%5E`.
- The URL path check runs on `vars::decoded_braces(url.path())`, because `Url::parse` percent-encodes a literal `{`/`}` in the path. Comparing against the raw path would let a path template through. The client mirror decodes the **whole** raw URL for the same reason, since it never parses it.
- A template's value can break the wire format even though the template text passed the client's validation: `check_resolved_value` therefore runs **after** substitution on resolved header values and multipart field values and answers `invalid-value:<field>=<glyph>`. Doing it before substitution only sees `{{ name }}`, and letting `http::HeaderValue` fail instead gives an unmapped English text the toast shows verbatim. HTAB stays allowed on both sides.
- Variables are global: no project or request scoping, and stored requests keep their templates as text after a variable is renamed or deleted, so the send fails with `unknown-var:`. Adding per-request scoping would need new tables and a different README contract.
- The keyring is Rust-only (`app.keyring()`), so no capability entry is required and none should be added; `services/vars.ts` throws the desktop-only guard before any invoke, and `/global-vars` renders the stub in the browser. On Linux with no Secret Service provider the plugin reports "no entry" rather than "no store", so do not try to turn that into a `secret-store:` error — the page's `vars.emptySecret` state is the honest answer, and `vars.secretMissing` is the text that explains the D-Bus requirement.

## B11. Structure (Rust refactoring history)

Rust: `cargo fmt` применён ко всему дереву (`reorder_imports`, width 100) и `cargo fmt --check`
чист; preflight gate `release.yml` «Rust checks» включает `cargo fmt --check` + `cargo clippy -- -D warnings`
(0 предупреждений после фазового прохода 6) + `cargo test` (210: 42 уникальных rest-теста после дедупа
повторного `#[test]` в `rest/httptests.rs`; прежние 211 дважды регистрировали один тест).
Фаза 5 сделана: `rest.rs` (3395 строк) → `rest/{url,subst,body,tabs,prepare,db,content}.rs`
(листья без тестов, url 52 … content 383) + `rest/mod.rs` core (~491: struct'ы RestProperty/RestFileRow/
RestProject/RestRequest*/RestResponse/CancelRegistry, DEFAULT_USER_AGENT, cmd_* врапперы —
`__cmd__*` артефакты таури-макроса живут в модуле `generate_handler!`, поэтому врапперы остаются в
core с исходной pub-видимостью; `pub(crate) use` реэкспортирует листья) + три `#[cfg(test)]` листа
`rest/{dbtests,resttests,httptests}.rs` (42 `#[test]`: 13/13/16; каждый лист несёт набор
хелперов зоны — memory_db/property/file_row/row_counts/simple_draft/plain_values/values_with_a_secret/
prepare_headers_adds_the_default_headers_and_the_dump_keeps_them — ровно один раз; неиспользуемые
копии вычищены, бюджеты 503/563/433, все ≤700). `pub(crate)` поля структур продвинуты там, где сплит
демотировал видимость (PreparedCall.body/headers/method/url). `db.rs` `..Default::default()` needless
update убран, `mod.rs` fold→`.any()`, too_many_arguments allow на двух cmd_ врапперах и load_request_values,
xsd.rs markup `#[allow(dead_code)]`, `#![allow(unused_imports)]` в mod.rs core use-блоке, `cargo clippy --fix`
по share.rs/vars.rs/wsdl/{store,xsd}.rs. Фаза 6: clippy-чистота (0 lib / 0 tests / workspace `-D warnings`),
дубль `#[test]` убран, fmt/clippy гейты включены в preflight release.yml.
Фаза 5/6 НЕ трогали: `src-tauri/src/share.rs` (940), `processor.rs` (1321), `wsdl/xsd/mod.rs` (2309, осознанное исключение бюджета фазы 7d-xsd — core 1367 + cfg тест zone_tests verbatim 939, решение «гибрид»: гейты fmt/clippy lib 0 / clippy tests 0 / cargo test 220 / npm 440 / check 0-0 / build ok),
Фаза 8 (по плану docs/refactoring/vars.md, сделано): `src-tauri/src/vars.rs` (1374) → `src-tauri/src/vars/` directory module — путь `crate::vars` и вся публичная поверхность не меняются; `pub use` реэкспортируют `list`/`create`/`update`/`delete`/`reveal`/`load_values`/`KeyringSecrets`/`substitute`/`substitute_url`/`template_names`/`first_template_name`/`decoded_braces`, поэтому `crate::vars::*` потребители (`rest/{prepare,subst,tabs,mod}.rs`, `rest/{resttests,httptests}.rs`, `commands/rest.rs`) не правились. Листья: `mod.rs` ядро (константы, модели, трейт SecretStore, проводка), `secret.rs` (KeyringSecrets + check_secret_size), `template.rs` (сканер/подстановка), `url.rs` (substitute_url + form_encode/form_decode), `values.rs` (load_values), `db.rs` (SQL-слой без keyring), `crud.rs` (оркестрация db+keyring), `varstests.rs` (тест-зона verbatim, `use crate::vars::*` + `use crate::vars::db::duplicate_error` вместо старых имён `use super::*`; `duplicate_error` доступен только по пути, glob `super::*` его не приносит). 5 `cmd_*` врапперов унесены move-only в `commands/vars.rs` (как фазы 7e/7g), пути `generate_handler!` в lib.rs → `commands::vars::cmd_*`. Продвинуты видимости: `pub(super)` в db.rs/template.rs для пересекающих границу имён, `pub(crate)` для list/create/update/delete/reveal. Отдельный лист с именем `vars` не заводить (E0255); `commands/vars.rs` — это другой модуль.
`wsdl/store.rs` (1607), `db.rs` (375 — в бюджете), перенос `cmd_*` в `src-tauri/src/commands/`
(список `generate_handler!` lib.rs 138-145 правится move-only)

Гейты (после дедупа фазы 6): cargo fmt --check clean, cargo clippy lib 0 / tests 0, cargo test 220, npm check 0/0, npm test 440, npm build ok.
Фаза 7e (move-only, коммит фазы 7e): 15 `cmd_*` врапперов REST вынесены из `rest/mod.rs` (core ~491→~205) в `src-tauri/src/commands/{mod.rs,rest.rs}` (pub(crate), `pub(crate) mod commands;` в lib.rs, пути `generate_handler!` `rest::cmd_*` → `commands::rest::cmd_*`); зона унесена вместе со своим use-head + добавлен `use crate::rest::*;` (pub(crate)-имена не поднимаются glob'ом кросс-модульно — без него E0425 на RestProperty/RestRequest/…); `CancelRegistry::{begin,clear,cancel}` продвинуты pub(crate) (E0624 из commands/rest.rs). Проверено: resttests/httptests/dbtests не ссылаются на cmd_* напрямую; wsdl/mod.rs cmd_* вынесены в commands/wsdl.rs (фаза 7g, move-only). Гейты: fmt clean, cargo build 0, cargo clippy lib 0 / tests 0, cargo test 220, npm test 440, check 0/0, build ok.
Фаза 7f (сделана): 13-строчный shim `src/lib/utils/rest.ts` удалён, 12 потребителей перенесены на доменные пути (см. строку фазы 7f выше); гейты зелёные (npm check 0/0, npm test 440, npm build, cargo fmt/clippy 0, cargo test 220).
Фаза 7g (сделана, move-only): 12 `cmd_*` WSDL-врапперов вынесены из `wsdl/mod.rs` (core 313→207) в `src-tauri/src/commands/wsdl.rs` (pub(crate), `pub(crate) mod wsdl;` в commands/mod.rs, пути `generate_handler!` `wsdl::cmd_*` → `commands::wsdl::cmd_*` в lib.rs, `mod store` продвинут `pub(crate)` для `use crate::wsdl::store;` вызовов, `WsdlFetchState::{cancel,queue_cancellation}` продвинуты pub(crate) (E0624)); wsdl/storetests.rs на cmd_* не ссылается; гейты зелёные (cargo fmt --check clean, cargo build 0, cargo clippy lib 0 / tests 0, cargo test 220).
Всё это — фаза 7, отдельным проходом; миграции схемы не выполнялись.

Документация: `doc/` → `docs/` (`features/`, `assets/screenshots/`, `adr/0001-feature-first.md`,
`README.md`-индекс). `AGENTS.md` (общие правила), `AGENTS.frontend.md` и `AGENTS.backend.md` остаются инженерным контрактом, `README.md` — продуктовым.
