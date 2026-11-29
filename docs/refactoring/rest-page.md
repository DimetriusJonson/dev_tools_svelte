# План рефакторинга `src/lib/features/rest/RestPage.svelte`

Исходник: `src/lib/features/rest/RestPage.svelte` — **1845 строк** (script 1–1108, markup 1110–1845).
Цель: вынести четыре области интерфейса в отдельные компоненты, не меняя поведения, IPC, схемы SQLite,
ключей i18n и публичного контракта страницы.

## 1. Целевая структура

```text
src/lib/features/rest/
├── RestPage.svelte                       # shell: состояние, IPC, layout, explorer, диалог секретов
├── RestResponseView.ts                      # чистая сборка модели ответа (новый)
├── constants.ts                          # METHODS, BODY_TYPES (новый)
└── components/
    ├── RestExplorer.svelte               # без изменений
    ├── RestReqParamsUrl.svelte           # новое: метод + URL + execute
    ├── RestReqParamsCommon.svelte        # новое: вкладки Headers / Query / Cookies / Raw
    ├── RestReqParamsBody.svelte          # новое: вкладки JSON / XML / Text / Form-encode / Form
    └── RestResponse.svelte               # новое: вкладки Response / Headers / Raw
```

| Файл | Ответственность | Источники в исходнике | Бюджет |
| --- | --- | --- | --- |
| `RestPage.svelte` | состояние, `$effect` выбора, autosave, все IPC-вызовы, cURL-экспорт и подстановка переменных, layout/resizer'ы, explorer, диалог `vars.secureWarning`, loading/empty-состояния | 1–108 (часть), 109–150, 152–198, 226–258 (часть), 260–437, 463–498 (часть), 537–905, 908–912, 947–1107, 1110–1143, 1388–1395, 1525–1532, 1792–1845 | ~1150 |
| `RestReqParamsUrl.svelte` | `<select>` метода, `<input>` URL с `aria-invalid`, круглая кнопка run/abort | markup 1144–1191, `METHODS` (109), `urlClass` (492–498) | ~95 |
| `RestReqParamsCommon.svelte` | таб-бар Headers/Query/Cookies/Raw, `PropertyEditor` ×3, read-only `CodeMirrorEditor` raw-превью, popover-меню cURL и его `<svelte:window>`-слушатели | markup 1227–1386, `curlMenu` (124), `openCurlMenu`/`closeCurlMenu`/`runCurlMenuAction`/`onWindowClick`/`onWindowKeydown` (914–946), `hintFor` (437–452), `queryRows`/`cookieRows` (194–195) | ~215 |
| `RestReqParamsBody.svelte` | таб-бар типов тела с точками ошибок, `formatBody`, `PropertyEditor` (form), вложенные табы Fields/Files + `PropertyFilesEditor`, `CodeMirrorEditor` тела | markup 1397–1522, `BODY_TYPES` (110), `formatBody` (500–514), `hintFor`/`fileHint` (437–461), `formIssues`/`multipart*`/`bodyIssues` (473–491) | ~230 |
| `RestResponse.svelte` | таб-бар Response/Headers/Raw, строка status/size/time + Save + панель инструментов, iframe-превью, таблица заголовков, raw-дамп | markup 1533–1790, `transformResponse`/`copyResponse`/`copyRawResponse` (516–535) | ~300 |
| `RestResponseView.ts` | `RestResponseView` + `buildResponseView()` — чистый вывод `status/size/time/language/headers/text/raw/attachmentName/isAttachment/isBinary/hasText/canFormat/canPreview/showSave` | derived-блок 200–258 | ~70 |

Итог: `RestPage.svelte` ≈ 1150 строк вместо 1845; четыре панели — 4 независимых файла.

## 2. Инварианты (не сломать)

- **Однонаправленный поток.** Все компоненты — controlled: получают данные пропсами, изменения
  сообщают колбэками. Никаких `bind:`, никаких записей в пропсы, никакого собственного IPC.
  Единственный источник истины — `active: RestRequest | null` в `RestPage.svelte`.
- **Autosave не обходится.** Любая правка обязана пройти через `patchActive()` (→ `scheduleSave()`,
  450 мс), иначе правка не попадёт в SQLite. Компоненты вызывают колбэк, страница делает
  `patchActive`.
- **Таблицы передаются целиком.** `patchActive` всегда мержит `body/headers/form/multipart/files`
  из `next`; компонент не имеет права отдавать частичную строку вместо массива.
- **`files` несут runtime `File`.** `RestFileRow.file` — объект этой сессии; компоненты обязаны
  передавать строки как есть, без клонирования/сериализации.
- **Открытые табы — часть записи запроса.** `setRequestTab`/`setMultipartTab`/`setResponseTab`
  остаются на странице (они пишут `request_tab`/`multipart_tab`/`response_tab`); компоненты только
  зовут `ontab`.
- **Валидация — те же чистые функции.** `validateProperties`, `validateQueryUrl`, `parseCookies`,
  `propertyFieldHint`, `validationMessage` вызываются в компонентах, где рисуются ячейки; страница
  сохраняет `validationFailure(active)` (= `blockedMessage(validateRequest(...))`) как единственный
  гейт для send/cURL/download. Дублирования логики нет — только повторный вызов чистых функций.
- **Ключи i18n не меняются.** `$t()` используется напрямую (стор глобальный). Запрещено вставлять
  `$t(...)` внутрь template literal в шаблоне — только в script.
- **`previewBoundary`** остаётся module-level константой страницы (raw-превью не должно «дрожать» на
  каждом нажатии клавиши).
- **`<svelte:window>`**: `onresize` остаётся на странице; `onclick`/`onkeydown` для меню cURL
  переезжают в `RestReqParamsCommon.svelte` вместе с логикой меню.
- Поведение, разметка (классы, `title`/`aria-label`, `role`) и порядок табов не меняются —
  `src/routes/rest/page.test.ts` (434 строки) должен остаться зелёным без правок логики.

## 3. Контракты компонентов

### 3.1 `RestReqParamsUrl.svelte`

```ts
let {
  method = 'GET',
  url = '',
  disabled = false,
  running = false,
  onmethod,
  onurl,
  onexecute
}: {
  method?: string;
  url?: string;
  disabled?: boolean;
  running?: boolean;
  onmethod: (method: string) => void;
  onurl: (url: string) => void;
  onexecute: () => void;
} = $props();

const queryIssues = $derived(validateQueryUrl(url));
const urlClass = $derived(/* тот же набор классов, что сейчас в строке 492–498 */);
```

Страница: `<RestReqParamsUrl method={active?.method ?? 'GET'} url={active?.url ?? ''} disabled={!active}
running={running} onmethod={(m) => patchActive({ method: m })} onurl={(u) => patchActive({ url: u })}
onexecute={runRequest} />`.

`urlClass` и `queryIssues` уходят из страницы (строки 469, 492–498).

### 3.2 `RestReqParamsCommon.svelte`

```ts
let {
  headers = [],
  url = '',
  tab = 'headers',
  rawText = '',
  hasTemplates = false,
  ontab,
  onheaders,
  onquery,
  oncookies,
  oncopycurl
}: {
  headers?: RestProperty[];
  url?: string;
  tab?: RequestTab;
  rawText?: string;
  hasTemplates?: boolean;
  ontab: (tab: RequestTab) => void;
  onheaders: (rows: RestProperty[]) => void;
  onquery: (rows: RestProperty[]) => void;
  oncookies: (rows: RestProperty[]) => void;
  oncopycurl: (shell: CurlShell) => void;
} = $props();
```

Внутри: `queryRows = $derived(parseQuery(url))`, `cookieRows = $derived(parseCookies(headers))`,
`headerIssues`/`queryIssues`/`cookieIssues`, `hintFor(kind)` (замыкание на `url`, как сейчас),
состояние `curlMenu` и функции меню, `<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />`.
`oncopycurl` страница связывает с существующим `copyRawCurl` (валидация + `exportCurl` остаются на
странице, потому что это подстановка переменных и диалог секретов).

Уходят со страницы: `queryRows`, `cookieRows` (194–195), `headerIssues`/`queryIssues`/`cookieIssues`
(468–472), `hintFor` (437–452), `curlMenu` (124), `openCurlMenu`/`closeCurlMenu`/
`runCurlMenuAction`/`onWindowClick`/`onWindowKeydown` (914–946), атрибуты `onclick`/`onkeydown` в
`<svelte:window>` (1110).

### 3.3 `RestReqParamsBody.svelte`

```ts
let {
  bodyType = 'json',
  body = '',
  form = [],
  multipart = [],
  files = [],
  multipartTab = 'fields',
  onbodytype,
  onbody,
  onform,
  onmultipartfields,
  onfiles,
  onmultiparttab
}: {
  bodyType?: BodyType;
  body?: string;
  form?: RestProperty[];
  multipart?: RestProperty[];
  files?: RestFileRow[];
  multipartTab?: MultipartTab;
  onbodytype: (type: BodyType) => void;
  onbody: (body: string) => void;
  onform: (rows: RestProperty[]) => void;
  onmultipartfields: (rows: RestProperty[]) => void;
  onfiles: (rows: RestFileRow[]) => void;
  onmultiparttab: (tab: MultipartTab) => void;
} = $props();
```

Внутри: `BODY_TYPES`, `MULTIPART_TABS`, `formIssues`/`multipartFieldIssues`/`multipartFileIssues`/
`multipartIssues`/`bodyIssues` (473–491), `hintFor('form'|'multipart')`, `fileHint`,
`formatBody()` (500–514) — форматирует и вызывает `onbody(...)`, `notify($t('formatter.invalid'), 'error')`
остаётся локальным.

Уходят со страницы: `BODY_TYPES` (110), `formatBody` (500–514), `hintFor`/`fileHint` (437–461),
`formIssues`/`multipartFieldIssues`/`multipartFileIssues`/`multipartIssues`/`bodyIssues` (473–491).

### 3.4 `RestResponse.svelte`

Модель ответа собирается чистой функцией, чтобы её можно было покрыть юнит-тестом и переиспользовать
в `downloadResponse`:

```ts
// src/lib/features/rest/RestResponseView.ts
export interface RestResponseView {
  status: number | null;
  size: number;
  time: number | null;
  headers: RestProperty[];
  text: string;
  language: 'json' | 'xml' | 'html' | 'text' | null;
  raw: string;
  attachmentName: string;
  isAttachment: boolean;
  isBinary: boolean;
  hasText: boolean;
  canFormat: boolean;
  canPreview: boolean;
  showSave: boolean;
}

export function buildResponseView(input: {
  response: RestResponse | null;
  savedBody: string;
  savedHeaders: RestProperty[];
  savedStatusLine: string;
  text: string;
}): RestResponseView;
```

Тело функции — дословный перенос derived-блока 200–258 (`detectLanguageFromHeaders`,
`filenameFromDisposition`, `isAttachmentDisposition`, `buildRawResponse`, `byteLength`, в том же
порядке проверок: `isBinary` учитывает `!language && contentType && !isAttachment`).

```ts
let {
  view,
  preview = false,
  saveResponse = false,
  downloading = false,
  tab = 'response',
  ontab,
  ontogglesave,
  ontransform,
  onpreview,
  ondownload,
  oncopy,
  oncopyraw
}: {
  view: RestResponseView;
  preview?: boolean;
  saveResponse?: boolean;
  downloading?: boolean;
  tab?: ResponseTab;
  ontab: (tab: ResponseTab) => void;
  ontogglesave: (checked: boolean) => void;
  ontransform: (kind: 'format' | 'unescape') => void;
  onpreview: () => void;
  ondownload: () => void;
  oncopy: () => void;
  oncopyraw: () => void;
} = $props();
```

`previewEnabled` остаётся `$state` страницы (она сбрасывает его в `selectRequest` и `runRequest`),
поэтому передаётся как `preview` + `onpreview`.

Уходят со страницы: derived 200–258 (кроме `dumpSource`/`rawRequestText`, которые нужны Common),
`transformResponse`/`copyResponse`/`copyRawResponse` (516–535). `copyRawResponse` становится
`() => copyText(responseView.raw)`.

### 3.5 Что остаётся в `RestPage.svelte`

- Импорты IPC (`services/rest`, `services/files`, `services/vars`, `services/db`).
- `projects/requests/active/activeId/activeProjectId`, `hydrated/loading/running/aborting`,
  `response`, `responseText`, `previewEnabled`, `downloading`, размеры/resizer'ы, `saveTimer`.
- `cloneRequest`, `selectRequest`, `selectProject`, `selectionKey`, `$effect` сохранения выбора,
  `toUpdate`, `flushSave`, `scheduleSave`, `patchActive`, `setBodyType`, `setRequestTab`,
  `setMultipartTab`, `setResponseTab`, обработчики таблиц (`onHeadersChange`…`onMultipartFileChange`),
  `validationFailure`, `runRequest`, `isSavableResponse`, `persistResponse`, `toggleSaveResponse`,
  CRUD проектов/запросов, `importCurl`, `refreshVars`, `withValues`, `curlCommand`,
  `revealSecureValues`, `exportCurl`, `resolveSecureExport`, `copyCurl`, `copyRawCurl`,
  `downloadResponse`, `clamp*`/`start*Resize`/`onWindowResize`, `onMount`.
- Layout: explorer + resizer, сетка `requestWidth | 10px | 1fr`, вертикальный resizer между
  запросом и ответом, loading/empty-состояния, диалог `vars.secureWarning`.

## 4. Пошаговый план

Каждая фаза заканчивается зелёными гейтами и не ломает следующие.

**Фаза 0 — база.** Зафиксировать гейты до правок: `npm run test` (401), `npm run check` (0/0),
`npm run build`, `npx vitest run src/routes/rest`. Прочитать `src/routes/rest/page.test.ts`, чтобы
знать, какие DOM-селекторы он использует (`title`/`aria-label` execute, табы по тексту, `role`).

**Фаза 1 — чистые модули.** Создать `RestResponseView.ts` и `constants.ts`; перенести derived 200–258 в
`buildResponseView`, `METHODS`/`BODY_TYPES` — в `constants.ts`. Страница пока рисует всё сама.
Добавить `RestResponseView.test.ts` (attachment/binary/save-checkbox/raw-dump/язык). Гейты.

**Фаза 2 — пилот `RestReqParamsUrl.svelte`.** Самый маленький компонент, задаёт конвенцию пропсов и
колбэков. Удалить `urlClass`/`queryIssues` из страницы. Гейты + `page.test.ts`.

**Фаза 3 — `RestResponse.svelte`.** Самый большой блок. Заменить markup 1533–1790 на компонент,
передать `view`, `preview`, `saveResponse={active.save_response}`, `downloading`, `tab={responseTab}`.
`downloadResponse` переписать на `responseView.attachmentName`. Гейты.

**Фаза 4 — `RestReqParamsBody.svelte`.** Перенести `formatBody`, `hintFor('form'|'multipart')`,
`fileHint`, `bodyIssues`; страница передаёт таблицы и колбэки на `patchActive`. Гейты.

**Фаза 5 — `RestReqParamsCommon.svelte`.** Перенести таб-бар, три `PropertyEditor`, raw-превью,
меню cURL и `<svelte:window>`-слушатели. Проверить, что `copyRawCurl` остаётся на странице и что
клик по пункту меню не закрывает его раньше времени (ловушка из `AGENTS.md` §7 про detached target).
Гейты.

**Фаза 6 — уборка и документация.** Удалить неиспользуемые импорты/derived/функции, проверить
`wc -l`, обновить `AGENTS.md` §3 (карта `features/rest/components/`) и §6 (Feature Implementation Map
для REST: перечислить четыре компонента и `RestResponseView.ts`). `README.md` не меняется — поведение
то же.

## 5. Риски и ловушки

1. **`<svelte:window>` в двух местах.** `onresize` — страница, `onclick`/`onkeydown` — только
   `RestReqParamsCommon`. Не дублировать: два обработчика `Escape`/клика безвредны, но лишний
   `curlMenu = null` в странице после переноса станет мёртвым кодом.
2. **Меню cURL и detached target.** `onWindowClick` обязан сохранить проверку
   `if (target && !target.isConnected) return;` и `closest('[role="menu"], [role="dialog"]')` —
   иначе пункт меню, который только меняет состояние, будет отменён обработчиком окна в том же тике.
3. **`role="menu"` без `tabindex`.** `npm run check` ругается на a11y, если добавлять `onclick` на
   контейнер меню. Логику кликов держать на `<button role="menuitem">`, как сейчас.
4. **`$t()` в template literal.** Все `aria-label`/`title` собираются в script (например
   `rowLabel`-подход из `WsdlExplorer.svelte`), не строкой в шаблоне.
5. **Порядок проверок в `isBinary`.** `!language && contentType.length > 0 && !isAttachment` —
   переносить дословно; перестановка ломает attachment-ветку.
6. **`patchActive` мержит таблицы.** Если компонент отдаст `onbody` только для `body`, страница всё
   равно возьмёт `headers/form/multipart/files` из `next` — это ожидаемо; не «оптимизировать»
   `patchActive` до частичного мержа.
7. **`previewEnabled`.** Сброс живёт в `selectRequest`/`runRequest`; не переносить в компонент, иначе
   после нового запроса останется старое превью.
8. **`files` с `File`.** Не маппить строки в компоненте (`{...row}` теряет `file` при сериализации
   только в `toUpdate`, но клон в компоненте сломает браузерную отправку).
9. **`dark`.** Не прокидывать пропсом: каждый компонент берёт `const dark = $derived($isDark)` сам
   (`stores/theme` глобальный), как `ComparePage`/`FormatterPage`.
10. **Тесты страницы.** `src/routes/rest/page.test.ts` монтирует `+page.svelte`; при переносе разметки
    не менять `title`/`aria-label`/тексты кнопок и табов, иначе тест придётся править (чего избегаем).

## 6. Тесты

- Существующие: `src/routes/rest/page.test.ts` — без изменений логики; при необходимости только
  селекторы, если они опирались на структуру контейнеров.
- Новые: `src/lib/features/rest/RestResponseView.test.ts` — attachment, binary, сохранённый ответ без
  status line, `canFormat`/`canPreview`/`showSave`.
- Опционально: `src/lib/features/rest/components/RestReqParamsCommon.test.ts` — открытие/закрытие
  меню cURL, клик по пункту не доходит до window-обработчика, detached target сохраняет меню
  (по образцу `features/wsdl/components/WsdlExplorer.test.ts`).
- Rust не затрагивается: `cargo test` остаётся 210.

## 7. Definition of Done

1. `npm run test` — 401+ зелёных (плюс новые тесты), `npm run check` — 0/0, `npm run build` — ок.
2. `RestPage.svelte` ≤ ~1150 строк; четыре новых компонента + `RestResponseView.ts` + `constants.ts`.
3. Поведение идентично: те же IPC-вызовы и их аргументы, те же ключи i18n, те же классы и
   `aria`-атрибуты, те же сохранённые табы и autosave 450 мс.
4. Нет новых зависимостей, иконок и схемы БД; `README.md` не меняется, `AGENTS.md` §3/§6 обновлён.
5. `cargo fmt --check` / `cargo clippy` / `cargo test` не затронуты (Rust не правится).

## 8. Вне области

- Перенос `RestExplorer.svelte`, `services/rest.ts`, `utils/http/*`, `utils/curl/*` — не трогаем.
- Вынос cURL-экспорта/подстановки переменных в отдельный модуль (`curl-export.ts`) — возможный
  следующий шаг, в этот план не входит.
- Любые изменения UI/UX, клавиатурных сокращений, порядка табов и текстов.
