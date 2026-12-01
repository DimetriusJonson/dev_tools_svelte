# План рефакторинга структуры проекта

Цель — привести дерево файлов к общепринятой для SvelteKit + Tauri практике: **feature-first** на фронтенде, тонкие route-адаптеры, один слой IPC, доменные модули в Rust, единые инструменты качества (lint/format/clippy) и предсказуемая документация. Поведение приложения не меняется: каждый этап — «переезд без правок логики», тесты остаются теми же (меняются только импорты).

## 1. Принципы

1. **Без изменения поведения.** Рефакторинг не трогает продуктовые контракты из `README.md`. Любая правка логики — отдельный PR после этапов.
2. **Один PR = один этап/одна фича.** Перемещения делать с `git mv`, чтобы история и `git diff -M` видели rename.
3. **Тесты — страховка.** До начала: `npm run test` (26 файлов, 409 кейсов), `npm run check` (0 ошибок/0 предупреждений), `cargo test` (194 теста). После каждого этапа — те же команды и то же количество тестов.
4. **Бюджет размера файла.** Svelte/TS: ≤ 400 строк; Rust: ≤ 700 строк. Файл больше — делится по ответственности, а не «по 500 строк».
5. **Направление зависимостей** (сверху вниз, обратных импортов нет):
   `routes → features → components | stores | utils`, `features → services → utils`, `services → utils`, `utils` — чистые функции без `@tauri-apps/*` и без DOM-состояния.
6. **Никаких barrel-файлов с побочными эффектами.** `index.ts` только реэкспортирует.

## 2. Текущее состояние (baseline)

| Область | Факт | Проблема |
| --- | --- | --- |
| `src/lib` | `components/`, `services/`, `stores/`, `utils/` | слои по технике, а не по фичам; компоненты фич лежат рядом с переиспользуемыми |
| `src/routes/rest/+page.svelte` | 1829 строк, script 1091 | страница = состояние + разметка + оркестрация + экспорт cURL |
| `src/routes/wsdl/+page.svelte` | 1574 строки, script 1017 | то же |
| `src/routes/global-vars/+page.svelte` | 558 строк | состояние таблицы в компоненте |
| `src/lib/utils/rest.ts` | 1596 строк, ~60 экспортов | query, cookies, headers, content-type, multipart, validation, raw dump, cURL — 8 доменов в одном файле |
| `src/lib/stores/i18n.ts` | 837 строк | один словарь на всё приложение |
| `src-tauri/src/rest.rs` | 3384 строки, 141 `fn` | модели + SQL + URL + multipart + заголовки + подстановка переменных + HTTP + 15 команд |
| `src-tauri/src/wsdl/xsd.rs` | 2299 строк | индекс XSD + принтер шаблона + комментарии |
| `src-tauri/src/wsdl/store.rs` | 1607 строк | проект/файл/дерево/состояние + тесты |
| `src-tauri/src/processor.rs` | 1332 строки | XML-стриминг + tolerant JSON + temp-файлы + команды |
| `src-tauri/src/vars.rs` | 1222 строки | CRUD + keyring + сканер + подстановка |
| `src-tauri/src/db.rs` | 855 строк | схема + миграции + editor/settings + share + WSDL-схема |
| `src-tauri/src/lib.rs` | 199 строк | tray + плагины + setup + регистрация 47 команд |
| Tooling | нет ESLint/Prettier/EditorConfig/rustfmt.toml; `cargo fmt --check` не проходит; clippy нет в CI | качество держится на ревью |
| Docs | `AGENTS.md` 168 KB, `README.md` 160 KB, `doc/` с планами | нет индекса и ADR |
| Root | `opencode.jsonc*` (4 файла), `screenshots/`, `doc/` | рабочий мусор в корне |

## 3. Целевая структура

### 3.1 Frontend

```text
src/
├── app.css
├── app.html
├── app.d.ts                      # типы SvelteKit/окружения (сейчас отсутствует)
├── lib/
│   ├── components/               # только переиспользуемое, без знания о фичах
│   │   ├── CodeMirrorEditor.svelte
│   │   ├── Icon.svelte
│   │   ├── Navbar.svelte
│   │   ├── PropertyEditor.svelte
│   │   ├── PropertyFilesEditor.svelte
│   │   ├── Toaster.svelte
│   │   └── UpdateBanner.svelte
│   ├── features/
│   │   ├── formatter/            # xml + json
│   │   │   ├── FormatterPage.svelte
│   │   │   ├── components/{SourcePanel,ResultPanel,ControlsColumn}.svelte
│   │   │   ├── formatter-page.svelte.ts
│   │   │   └── index.ts
│   │   ├── url/
│   │   ├── compare/
│   │   ├── share/
│   │   │   ├── SharePage.svelte
│   │   │   ├── components/{UploadCard,RetentionSelect,LinkTab}.svelte
│   │   │   └── index.ts
│   │   ├── view/
│   │   ├── rest/
│   │   │   ├── RestPage.svelte
│   │   │   ├── components/
│   │   │   │   ├── RestExplorer.svelte
│   │   │   │   ├── RequestPanel.svelte
│   │   │   │   ├── RequestTabs.svelte
│   │   │   │   ├── ResponsePanel.svelte
│   │   │   │   ├── ResponseTabs.svelte
│   │   │   │   ├── CurlDialog.svelte
│   │   │   │   └── VarsDialog.svelte
│   │   │   ├── rest-page.svelte.ts    # runes-состояние страницы
│   │   │   ├── persistence.ts         # debounce, toUpdate, selection
│   │   │   ├── export.ts              # cURL export + secure values
│   │   │   └── index.ts
│   │   ├── wsdl/                      # аналогично rest
│   │   └── global-vars/
│   ├── services/                 # единственная граница Tauri IPC
│   │   ├── ipc.ts                # isTauriRuntime, invokeCommand (из db.ts)
│   │   ├── db.ts files.ts rest.ts share.ts updater.ts vars.ts wsdl.ts
│   ├── stores/                   # только кросс-фичевое UI-состояние
│   │   ├── i18n/                 # index.ts + en.ts + ru.ts + parity.test.ts
│   │   ├── theme.ts toast.ts update.ts share-draft.ts
│   ├── utils/
│   │   ├── http/{query,cookies,headers,content-type,multipart,raw-dump}.ts
│   │   ├── curl/{tokenize,parse,build}.ts
│   │   ├── validation/{rules,render}.ts
│   │   ├── formatters/{xml,json,tolerant,index}.ts
│   │   ├── vars/ (scanner, render, errors)
│   │   ├── wsdl/ (envelope, headers, errors, curl)
│   │   ├── diff.ts update.ts splash.ts clipboard.ts
│   └── types/                    # общие wire-типы (RestProperty, RestResponse, …)
├── routes/                       # только адаптеры
│   ├── +layout.svelte +layout.ts +page.ts
│   ├── xml/+page.svelte          # <FormatterPage mode="xml" />
│   ├── json/+page.svelte         # <FormatterPage mode="json" />
│   ├── url/+page.svelte          # <UrlPage />
│   ├── compare/+page.svelte      # <ComparePage />
│   ├── share/+page.svelte        # <SharePage />
│   ├── view/+page.svelte         # <ViewPage />
│   ├── rest/+page.svelte         # <RestPage />
│   ├── wsdl/+page.svelte         # <WsdlPage />
│   └── global-vars/+page.svelte  # <GlobalVarsPage />
└── test/
    ├── setup.ts                  # бывший src/lib/test-setup.ts
    └── setup.test.ts
```

Правила:
- `src/routes/**/+page.svelte` — не более ~20 строк: импорт фичи и её рендер.
- Тесты остаются рядом с модулем (`*.test.ts`), кроме setup/инфраструктуры — они в `src/test/`.
- `features/*/*.svelte.ts` — состояние через runes, чтобы страница не была «бог-компонентом»; экспорт функций, а не глобальных мутабельных синглтонов.
- `PropertyEditor`/`PropertyFilesEditor` остаются в `components/`: они переиспользуются `/rest` и `/wsdl`. `RestExplorer`/`WsdlExplorer`/`XmlJsonFormatter` переезжают в свои фичи.

### 3.2 Rust

```text
src-tauri/src/
├── main.rs
├── lib.rs                    # только Builder, плагины, manage, run
├── app/
│   ├── setup.rs              # init_database, manage state, deep link
│   ├── tray.rs               # TRAY_MENU_ITEMS, TrayAction, tray_action_for + тесты
│   └── window.rs             # show_main_window, close-to-tray
├── commands/                 # тонкие #[tauri::command] обёртки, без логики
│   ├── mod.rs
│   ├── db.rs rest.rs wsdl.rs share.rs vars.rs update.rs
├── db/
│   ├── mod.rs                # AppDb, init_schema
│   ├── schema.rs             # CREATE TABLE / индексы
│   ├── migrate.rs            # ensure_column + миграции
│   ├── editor.rs settings.rs
│   └── shared_uploads.rs
├── rest/
│   ├── mod.rs                # реэкспорты
│   ├── model.rs              # RestProperty, RestRequest, RestResponse, …
│   ├── store.rs              # SQL: проекты, запросы, свойства, form/multipart/files
│   ├── url.rs                # normalize_rest_url, has_url_scheme, query/substitute_url
│   ├── content_type.rs       # language_for_*, is_text_content_type, disposition, filename
│   ├── multipart.rs          # encode_multipart, dump, form encode, boundaries
│   ├── headers.rs            # prepare_headers, build_raw_request, status line
│   ├── variables.rs          # substitute_rows/body, referenced/reject templates
│   ├── http.rs               # prepare_call, execute, download, cancel
│   └── tests.rs              # #[cfg(test)] mod tests
├── wsdl/
│   ├── mod.rs model.rs
│   ├── parser/{mod,dom,parse,fetch}.rs
│   ├── xsd/{mod,index,printer,comments}.rs
│   ├── store/{mod,projects,files,operations,state}.rs
│   └── tests.rs
├── vars/{mod,model,store,secrets,template,tests}.rs
├── share/{mod,model,store,retention,deep_link,tests}.rs
├── processing/{mod,xml,json,tolerant,file,tests}.rs
├── http_server.rs            # axum-роутер (или share/http_server.rs)
└── update.rs
```

Правила:
- `commands/*` содержит только `#[tauri::command(rename_all = "snake_case")]`, парсинг аргументов и вызов доменной функции. Имена команд не меняются — фронтенд не трогаем.
- Команды обязаны жить в подмодуле и регистрироваться как `commands::rest::cmd_*` (ограничение `__cmd__*`, уже описано в `AGENTS.md`).
- Тесты — в `tests.rs` рядом с модулем, а не в конце 3000-строчного файла.
- `lib.rs` не знает про SQL и HTTP; только wiring.

### 3.3 Конфигурация, тесты, CI

```text
.editorconfig
.prettierrc.json  .prettierignore
eslint.config.js
rustfmt.toml      clippy.toml
vitest.config.ts          # вынести test из vite.config.ts
src/app.d.ts
.nvmrc                    # 22.20
docs/
├── README.md             # индекс документации
├── architecture.md
├── features/{rest,wsdl,share,vars,formatter}.md
├── adr/0001-feature-first.md
└── assets/screenshots/
```

## 4. Этапы

### Этап 0. Фиксация baseline и инструменты (0.5–1 день)

1. Создать ветку `refactor/structure`, поставить тег/записать SHA baseline.
2. Зафиксировать метрики: 409 фронтенд-тестов, 194 Rust-теста, `svelte-check` 0/0, размеры файлов из §2.
3. Добавить:
   - `.editorconfig` (LF, UTF-8, tab для Svelte/TS как сейчас, 4 пробела для Rust);
   - `.prettierrc.json` + `.prettierignore` (`build/`, `.svelte-kit/`, `src-tauri/target/`, `*.md` при необходимости);
   - `eslint.config.js` (flat config: `typescript-eslint`, `eslint-plugin-svelte`, `eslint-config-prettier`);
   - `rustfmt.toml` (`edition = "2021"`, `max_width = 100`);
   - `vitest.config.ts`, перенос `test` из `vite.config.ts`;
   - `src/app.d.ts`, `.nvmrc`, `"engines": { "node": ">=22.20 <23" }` в `package.json`;
   - скрипты: `lint`, `lint:fix`, `format`, `format:check`, `test:coverage`.
4. Прогнать `cargo fmt` **один раз** отдельным коммитом (`style(rust): apply rustfmt`), затем включить `cargo fmt --check` в `preflight`.
5. Добавить `cargo clippy --all-targets -- -D warnings` в `preflight`; появившиеся замечания чинить отдельными коммитами.
6. Проверка: `npm run lint`, `npm run format:check`, `cargo fmt --check`, `cargo clippy`, `npm run test`, `cargo test`.

Риск: форматирование всего Rust-дерева даёт большой diff. Митигация: один изолированный коммит только с `cargo fmt`, без перемещений.

### Этап 1. Гигиена репозитория и документация (0.5 дня)

1. `doc/` → `docs/`; `doc/wsdl_page/*` → `docs/features/wsdl/`; `screenshots/` → `docs/assets/screenshots/`.
2. `opencode.jsonc*` → `.opencode/` (или оставить в `.gitignore`, но убрать из корня).
3. `README.md` оставить продуктовой истиной, но разбить на индекс + `docs/features/*.md`; в `README.md` — краткое описание и ссылки. **Обновить «Documentation Contract» в `AGENTS.md`** в том же PR.
4. `AGENTS.md` сократить до инженерного контракта (карта файлов, команды, инварианты) со ссылками на `docs/`; длинные разделы фич вынести.
5. Добавить `docs/adr/0001-feature-first.md` с решением и альтернативами.
6. Проверка: ссылки в markdown резолвятся, `npm run check` не затронут.

### Этап 2. Выделение фич на фронтенде (2–3 дня, по одной фиче за PR)

Порядок — от простого к сложному, чтобы набить руку на малом:

1. `formatter` (xml/json): `XmlJsonFormatter.svelte` → `features/formatter/FormatterPage.svelte`; панели вынести в `components/`. `routes/xml|json/+page.svelte` → 3 строки.
2. `url`, `compare`, `view` — страницы уже небольшие, переносим целиком в `features/*/*Page.svelte`, route-файл — адаптер.
3. `share`: `SharePage.svelte` + `UploadCard`, `RetentionSelect`, `LinkTab`; `routes/share/+page.svelte` — адаптер.
4. `global-vars`: вынести состояние таблицы (строки, `revealed`, `secretless`, таймеры, debounce) в `global-vars-page.svelte.ts`; компоненты `VarRow`, `VarDraftRow`, `ConfirmStrip`.
5. `rest`:
   - `rest-page.svelte.ts`: `active`, `headers`, `form`, `multipart`, `files`, `response`, `tabs`, `vars`, `curl`-состояние;
   - `persistence.ts`: `toUpdate`, debounce, `loadRestSelection`/`saveRestSelection`;
   - `export.ts`: `exportCurl`, `revealSecureValues`, `resolveSecureExport`;
   - компоненты: `RequestPanel`, `ResponsePanel`, `RequestTabs`, `ResponseTabs`, `CurlDialog`, `VarsDialog`, `RestExplorer`.
6. `wsdl`: аналогично; `export.ts` для `exportSoapCurl`, `request-panel`, `response-panel`, `WsdlExplorer`.

Правила переноса:
- Логика не переписывается: сначала `git mv` + правка импортов, потом (отдельным PR) — разбиение на модули.
- Экспорты, которые читают тесты (`execute`, `escapeSource`, `shareOutput`, `downloadOutput`), сохранить в `features/*/index.ts`.
- `page.test.ts` переезжает рядом с фичей (`features/rest/RestPage.test.ts`) или остаётся в `routes/rest/page.test.ts` как smoke-тест адаптера — выбрать одно и зафиксировать в `AGENTS.md`. Рекомендуется: тест компонента — рядом с фичей, тест адаптера — в route.
- Проверка после каждой фичи: `npm run test`, `npm run check`, `npm run build`; число тестов не уменьшилось.

### Этап 3. Разбиение `utils` и i18n (1–2 дня)

1. `utils/rest.ts` → `utils/http/*` и `utils/curl/*`:
   - `query.ts`: `parseQuery`, `buildQuery`, `updateUrlQuery`, `decodeQueryPart`, `splitFragment`;
   - `cookies.ts`: `parseCookies`, `buildCookieHeader`, `setCookieRows`;
   - `headers.ts`: `getHeader`, `filenameFromDisposition`, `isAttachmentDisposition`, `defaultContentType`;
   - `content-type.ts`: `bodyTypeFromContentType`, `detectLanguageFromContentType`, `detectLanguageFromHeaders`, `contentTypeForFilename`;
   - `multipart.ts`: `buildMultipartPreview`, `buildMultipartFormData`, `multipartBoundary`, `MEDIA_TYPES`;
   - `validation/rules.ts`: типы `ValidationKind`, `validate*`;
   - `validation/render.ts`: бывший `utils/validation.ts`;
   - `raw-dump.ts`: `buildRawRequestPreview`, `buildRawResponse`, `formatRestSize`, `formatRestTime`;
   - `curl/{tokenize,parse,build}.ts`.
2. Оставить `utils/rest.ts` как тонкий реэкспорт на один релиз, чтобы не ломать импорты; затем удалить и перевести импорты.
3. `utils/wsdl.ts` → `utils/wsdl/{envelope,headers,errors,curl}.ts` (по фактическим группам).
4. `stores/i18n.ts` → `stores/i18n/{index,en,ru}.ts`; `i18n.test.ts` переносит проверку паритета ключей/плейсхолдеров на объединённые словари.
5. Проверка: `npm run test` (все `utils/*.test.ts` зелёные), `svelte-check`.

Риск: цикл `rest.ts ↔ vars.ts`, уже описанный в `AGENTS.md` (`TEMPLATE_SPAN` дублируется намеренно). После разбиения правило сохранить: `utils/http/*` не импортирует `utils/vars/*`; общий сканер — в `utils/vars/scanner.ts`, а `http/validation` получает его через параметр или локальную копию с тестом на совпадение.

### Этап 4. Слой IPC и общие типы (0.5–1 день)

1. `services/ipc.ts`: `isTauriRuntime`, `invokeCommand` (вынести из `db.ts`); `db.ts` реэкспортирует для совместимости.
2. Wire-типы (`RestProperty`, `RestFileRow`, `RestResponse`, `Wsdl*`, `GlobalVar`, `SharedUpload*`) — в `src/lib/types/*.ts`; `utils` и `services` импортируют оттуда. Типы, которые сейчас дублируются, свести в один источник.
3. `services/*` остаются единственным местом с `@tauri-apps/*`; `utils/*` не импортирует `services/*` (сейчас нарушение только в `utils/clipboard.ts` — перенести `isTauriRuntime` в `utils/runtime.ts` или оставить явное исключение в ADR).
4. Проверка: `grep -r "@tauri-apps" src/lib/utils src/lib/components` пуст; `npm run check`.

### Этап 5. Rust: доменные модули (3–5 дней, по модулю за PR)

1. `db.rs` → `db/{schema,migrate,editor,settings,shared_uploads}.rs`. Схема и `ensure_column` остаются единственным местом миграций.
2. `rest.rs` → `rest/{model,store,url,content_type,multipart,headers,variables,http}.rs` + `commands/rest.rs`.
   - `cmd_*` переезжают в `commands/rest.rs`; доменные функции сохраняют имена и сигнатуры.
   - `RestCancelState` — в `rest/cancel.rs`.
3. `vars.rs` → `vars/{model,store,secrets,template}.rs` + `commands/vars.rs`.
4. `share.rs` → `share/{model,store,retention,deep_link}.rs` + `commands/share.rs`; `http_server.rs` оставить в `share/`.
5. `processor.rs` → `processing/{xml,json,tolerant,file}.rs` + `commands/db.rs` (или `commands/processing.rs`).
6. `wsdl/xsd.rs` → `wsdl/xsd/{index,printer,comments}.rs`; `wsdl/store.rs` → `wsdl/store/{projects,files,operations,state}.rs`; `wsdl/parser.rs` → `wsdl/parser/{dom,parse,fetch}.rs`.
7. `lib.rs` → `app/{setup,tray,window}.rs`; `generate_handler!` собирается из `commands::*`.
8. Тесты: `#[cfg(test)] mod tests` в конце каждого большого файла → `tests.rs` рядом; интеграционные (`src-tauri/tests/http_client.rs`) не трогаем.
9. Проверка после каждого модуля: `cargo test`, `cargo fmt --check`, `cargo clippy -- -D warnings`, `npm run tauri build -- --no-bundle` (smoke).

Инварианты, которые нельзя потерять при переносе (из `AGENTS.md`):
- имена Tauri-команд и `rename_all = "snake_case"`;
- `project_id IS ?1` для `''`-бакета WSDL;
- детерминированные id `service_id`/`operation_id`;
- ленивое создание `wsdl_operation_state`;
- `ensure_column` для новых колонок;
- маскирование секретов в `raw_request`;
- SQL-вычисление expiry без chrono;
- `panic = "abort"` и профиль release.

### Этап 6. Тестовая инфраструктура (1 день)

1. `src/lib/test-setup.ts` → `src/test/setup.ts`; `vitest.config.ts` подключает его.
2. Добавить `@vitest/coverage-v8` и `test:coverage`; порог не блокирующий на первом шаге, затем `lines: 70` для `src/lib/utils` и `src/lib/features/*/logic`.
3. Разделить юнит- и компонентные тесты: `*.test.ts` (чистые) и `*.svelte.test.ts` (монтирование) — по возможности; не обязательно в одном PR.
4. Для Rust — оставить встроенные тесты; опционально `cargo llvm-cov` в отдельном job (не блокирующий).
5. Проверка: `npm run test`, `npm run test:coverage`, `cargo test`.

### Этап 7. CI и Definition of Done (0.5 дня)

Обновить `.github/workflows/release.yml` (job `preflight`):
1. `npm ci` → `npm run format:check` → `npm run lint` → `npm run check` → `npm run test` → `npm run build`.
2. `cargo fmt --check` → `cargo clippy --all-targets -- -D warnings` → `cargo test`.
3. Кэш: `swatinem/rust-cache` уже есть; добавить кэш npm (есть).
4. (Опционально) `npm audit --omit=dev` и `cargo audit` как non-blocking job.
5. Обновить `AGENTS.md`: убрать примечание «`cargo fmt --check` не входит в release gate», добавить `lint`/`format` в список команд, зафиксировать бюджеты файлов и правила импортов.

### Этап 8. Финальная сверка (0.5 дня)

1. Пройти по `AGENTS.md` §3 «Directory Map» и привести к фактическому дереву.
2. Проверить, что каждый файл из карты существует, а каждый новый модуль описан.
3. `git diff --stat` по baseline: только перемещения и импорты, без изменений в `README.md`-контрактах (кроме структуры docs).
4. Финальный прогон: `npm run format:check && npm run lint && npm run check && npm run test && npm run build && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.

## 5. Критерии приёмки

- `src/routes/**/+page.svelte` ≤ 20 строк, вся логика — в `src/lib/features/*`.
- Ни один `.svelte`/`.ts`/`.rs` файл не превышает бюджет (400/700 строк); исключения — сгенерированные файлы и словари i18n (≤ 400 строк на язык).
- `src/lib/utils/*` не импортирует `@tauri-apps/*` и `src/lib/services/*`.
- `src/lib/services/*` — единственная граница IPC; `invoke` встречается только там.
- `cargo fmt --check` и `cargo clippy -D warnings` зелёные и включены в CI.
- `npm run lint`, `npm run format:check`, `npm run test`, `npm run check`, `npm run build`, `cargo test` зелёные.
- Количество тестов не уменьшилось; поведение подтверждено существующими тестами без правок ожиданий.
- `AGENTS.md` и `README.md` соответствуют новому дереву; `docs/` содержит индекс и ADR.

## 6. Риски и митигация

| Риск | Митигация |
| --- | --- |
| Большие diff-ы, конфликты в параллельных ветках | один модуль/фича за PR, `git mv`, freeze на время этапа |
| Случайное изменение поведения при «заодно почистим» | правило «move-only»; любые правки логики — отдельный PR с тестом |
| Циклические импорты после разбиения `utils` | правило слоёв + `madge`/`eslint-plugin-import` (проверка циклов) в CI |
| Потеря Tauri-регистрации команд | `generate_handler!` собирается из `commands::*`, smoke `tauri build --no-bundle` |
| Rustfmt-шум | отдельный `style(rust)` коммит до перемещений |
| Тесты маршрутов ломаются при переносе страниц | тест компонента переносится вместе с компонентом; route-тест — smoke |
| Раздувание i18n при разбиении | один `en.ts`/`ru.ts` на namespace, паритет-тест на объединённом словаре |

## 7. Вне рамок

- Изменение UX/поведения, новые фичи, миграции БД (кроме уже существующих `ensure_column`).
- Переход на другой state-manager, router, UI-библиотеку.
- Генерация TS-типов из Rust (`ts-rs`) — только ADR-кандидат, не в этом рефакторинге.
- Замена `rusqlite`/`quick-xml`/`reqwest`, добавление `tauri-plugin-sql`.
- E2E/Playwright — отдельная инициатива.

## 8. Последовательность коммитов (пример)

```text
chore(tooling): add prettier, eslint, editorconfig, rustfmt
style(rust): apply rustfmt across src-tauri
ci: run fmt, clippy, lint and build in preflight
docs: move doc/ and screenshots/ into docs/, add ADR
refactor(routes): make xml/json/url/compare adapters over feature pages
refactor(formatter): extract FormatterPage and panels
refactor(share): extract SharePage and upload components
refactor(global-vars): extract page state and row components
refactor(rest): extract RestPage, panels, persistence and cURL export
refactor(wsdl): extract WsdlPage, panels and SOAP export
refactor(utils): split rest.ts into http/ and curl/
refactor(i18n): split dictionaries per namespace
refactor(types): centralize wire types and IPC helpers
refactor(rust): split db, rest, vars, share, processor, wsdl modules
refactor(rust): move tauri commands into commands/ and slim lib.rs
test: move setup to src/test and add coverage config
docs: sync AGENTS.md directory map and command list
```
