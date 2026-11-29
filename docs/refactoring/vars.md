# План рефакторинга `src-tauri/src/vars.rs`

Исходник: `src-tauri/src/vars.rs` — 1374 строки, 39 тестов.
Цель: декомпозиция по слоям (ядро / keyring / SQL / логика / сканер шаблонов / URL / Tauri-команды)
без изменения поведения, схемы SQLite, кодов ошибок и публичного пути `crate::vars`.

## 1. Целевая структура

`vars.rs` → каталог `src-tauri/src/vars/` (directory module, путь `crate::vars` не меняется)
+ врапперы команд в существующий `commands/`:

| Файл | Слой | Строки-источники | Бюджет |
| --- | --- | --- | --- |
| `vars/mod.rs` | ядро: константы, модели, трейт, проводка модулей, `pub use` | 1–18, 20–48, 50–56 | ~120 |
| `vars/secret.rs` | keyring: `KeyringSecrets` + `impl SecretStore`, `check_secret_size` | 58–94, 342–347 | ~85 |
| `vars/template.rs` | сканер/подстановка: `is_valid_name`, `template_at`, `template_names`, `has_template`, `substitute`, `first_template_name`, `decoded_braces` | 96–109, 111–131, 133–156, 158–182, 184–192, 244–246 | ~150 |
| `vars/url.rs` | URL-слой: `substitute_url`, `form_encode`, `form_decode` | 194–242, 349–364, 366–401 | ~95 |
| `vars/values.rs` | выборка значений запроса: `load_values` | 248–295 | ~55 |
| `vars/db.rs` | SQL: `find_row`, `duplicate_name`, `duplicate_error`, `count_rows`, `read_one`, `list` | 297–311, 313–340, 481–510, 411–440 | ~140 |
| `vars/crud.rs` | логика: `validate_name`, `create`, `update`, `delete`, `reveal` (оркестрация db + keyring) | 403–409, 442–479, 512–592, 594–622 | ~200 |
| `commands/vars.rs` | Tauri-врапперы `cmd_*` (move-only, как фазы 7e/7g) | 624–692 | ~85 |
| `vars/varstests.rs` | `#[cfg(test)]`-зона: `MemorySecrets` + 39 тестов, verbatim | 694–1374 | ~690 |

Проводка в `mod.rs`:

```rust
pub(crate) mod secret;
pub(crate) mod template;
pub(crate) mod url;
pub(crate) mod values;
pub(crate) mod db;
pub(crate) mod crud;
#[cfg(test)]
pub(crate) mod varstests;

pub use crud::{create, delete, reveal, update};
pub use db::list;
pub use secret::KeyringSecrets;
pub use template::{decoded_braces, first_template_name, has_template, substitute, template_names};
pub use url::substitute_url;
pub use values::load_values;
```

`SecretStore`, `VarValues`, `GlobalVar`, `GlobalVarInput` и 4 константы (`KEYRING_SERVICE`,
`SECRET_MASK`, `MAX_SECRET_CHARS`, `MAX_NAME_CHARS`) остаются в `mod.rs` (ядро), потому что их видят
и `secret`, и `crud`, и `rest/*`.

## 2. Обязательные инварианты (не сломать)

- **Имя модуля.** Каталог `vars/` — всё ещё `crate::vars`, поэтому все
  `crate::vars::{self, VarValues}`, `vars::substitute`, `vars::KeyringSecrets`, `vars::SECRET_MASK`,
  `vars::load_values`, `vars::decoded_braces`, `vars::first_template_name`, `vars::template_names`,
  `vars::substitute_url` в `rest/{prepare,subst,tabs,mod}.rs`, `commands/rest.rs`,
  `rest/{resttests,httptests}.rs` остаются как есть. **Не** заводить `vars/vars.rs` и не вводить
  вложенный `mod vars` — это тот самый E0255, о котором предупреждает §10 `AGENTS.md`.
- **Видимость.** Приватные ныне функции пересекают границу модуля: `pub(super)` для `is_valid_name`,
  `template_at`, `form_encode`, `form_decode`, `find_row`, `read_one`, `count_rows`,
  `duplicate_name`, `duplicate_error`, `validate_name`; `pub(crate)` для
  `list`/`create`/`update`/`delete`/`reveal` (их зовёт `commands/vars.rs`).
- **Комментарии-контракты переносятся дословно**: `SECRET_MASK`, `check_secret_size` (лимит в
  *символах*), `substitute_url` (пересборка из raw-сегментов, `form_encode` только для изменённой
  пары), `decoded_braces` (`%7B`/`%7b`), ветки `update` (plain↔secure, `value: null` = «не трогать»),
  `delete` (идемпотентная потеря keyring-записи). Это часть спецификации, а не украшение.
- **Поведение не меняется**: коды ошибок (`duplicate-name:`, `invalid-name:`, `secret-missing:`,
  `secret-store:`, `secret-too-large`, `unknown-var:`, `unresolved-template:`), схема SQLite,
  сигнатуры invoke, `rename`/`rename_all` у команд.
- **`lib.rs`**: `mod vars;` остаётся, добавляется `commands::vars`; в `generate_handler!` пути
  `vars::cmd_*` → `commands::vars::cmd_*`.
- **Тесты**: зона переносится verbatim, `use super::*;` заменяется на `use crate::vars::*;` +
  точечные `use crate::vars::template::…` / `use crate::vars::url::…` для приватных имён;
  `MemorySecrets` остаётся под `#[cfg(test)]` внутри `varstests.rs`.

## 3. Фазы (по коммиту на фазу, после каждой — гейты)

**Фаза A — каркас.** `git mv src-tauri/src/vars.rs src-tauri/src/vars/mod.rs`, `mkdir`, объявить
пустые листья, перенести в них код без правок логики, добавить `pub use`. `cargo build` +
`cargo test` зелёные, `git diff --stat src-tauri/src/rest` пуст.

**Фаза B — keyring и логика.** `secret.rs`, `db.rs`, `crud.rs`; продвинуть видимость;
`commands/vars.rs` + `commands/mod.rs` + `lib.rs`. Проверить, что `rest/tabs.rs`
(`vars::KeyringSecrets::new(handle)`) и `commands/rest.rs` компилируются без изменений.

**Фаза C — тест-зона.** `varstests.rs`; убедиться, что все 39 `#[test]` собираются и проходят
(счётчик `cargo test` = 210, как в preflight).

**Фаза D — бюджет и чистота.** `wc -l` по каждому файлу ≤ 700 (ожидаемо максимум ~690 у
`varstests.rs`); при желании разделить его на `crudtests.rs` (~380) и `templatetests.rs` (~250),
чтобы каждый лист тестировал свой слой; `cargo fmt`,
`cargo clippy --all-targets -- -D warnings` (0 предупреждений, без `#![allow(unused_imports)]` —
лишние импорты не тащить, а `pub use` делают их используемыми).

**Фаза E — документация.** `AGENTS.md`: §3 (дерево `src-tauri/src/vars/` + `commands/vars.rs`),
§5 «Global variables and substitution (desktop)» — ссылки на новые файлы, §6 карта фичи, §10 —
уточнить, что каталог `vars/` разрешён (путь `crate::vars` сохранён), а вложенный лист с именем
`vars` — нет. `README.md` не меняется: поведение идентично.

## 4. Гейты приёмки

```bash
cargo fmt --check --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml          # 210, из них 39 в vars
cargo build --manifest-path src-tauri/Cargo.toml
wc -l src-tauri/src/vars/*.rs src-tauri/src/commands/vars.rs
git diff --stat src-tauri/src/rest src-tauri/src/commands/rest.rs   # пусто
```

Фронтенд не затрагивается: `npm run test` / `check` / `build` достаточно прогнать один раз на
финальном коммите.

## 5. Отклонённая альтернатива

Оставить 5 `cmd_*` в `vars/mod.rs` (минимальный диф) — отвергнуто: `rest` и `wsdl` уже вынесли
врапперы в `commands/` (фазы 7e/7g), и смешивать две конвенции в одном дереве дороже, чем один
дополнительный файл.
