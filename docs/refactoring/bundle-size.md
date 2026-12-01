# План устранения предупреждения Vite о размере чанка

> Статус: **выполнено** 2026-12-01 (вариант A с перегруппировкой из §4.1). Предупреждения нет,
> максимальный чанк 291 908 B. Запись о группах — в `AGENTS.md` (§2, скрипты сборки).

## 1. Контекст

`npm run build` выдаёт:

```text
(!) Some chunks are larger than 500 kB after minification.
```

Замер базовой линии (`npm run build` до правок, `find build/_app/immutable -type f -name '*.js' -printf '%s %p\n' | sort -rn`):

| Чанк | Размер |
| --- | --- |
| `chunks/BgkJfDGh.js` | 589 130 B |
| `nodes/6.*.js` | 66 756 B |
| `nodes/10.*.js` | 62 736 B |
| `chunks/CPLcv2Zx.js` | 58 837 B |

Содержимое проблемного чанка — весь стек CodeMirror 6 (`@codemirror/view`, `state`, `language`,
`commands`, `search`, `autocomplete`, `lint`, `lang-xml/json/html`, `theme-one-dark`, `@lezer/*`).
Он импортируется `src/lib/components/CodeMirrorEditor.svelte`, который статически подключают
`formatter`, `url` (нет), `compare`, `share`, `view`, `rest`, `wsdl`, поэтому Rollup выносит
библиотеку в один общий vendor-чанк для всех маршрутов.

Порог предупреждения — `build.chunkSizeWarningLimit` по умолчанию 500 000 B (после minify).

## 2. Цель и критерии приёмки

- Ни один JS-чанк в `build/_app/immutable/**` не превышает 500 000 B.
- `npm run build` завершается без предупреждения о размере чанков.
- Поведение редактора не меняется: языки `xml|json|html|text`, подсветка, read-only,
  placeholder, тема, `setHighlights`/`clearHighlights`/`focusEditor`/`getEditorValue`.
- Не меняются публичные props и экспортируемые методы `CodeMirrorEditor.svelte`.
- Проходят `npm run test`, `npm run check`, `npm run build`, `cargo test --manifest-path src-tauri/Cargo.toml`.
- Desktop-сборка (`npm run tauri build -- --no-bundle` или `npm run tauri dev`) открывает
  `/xml`, `/json`, `/compare`, `/rest`, `/wsdl`.

Не входит в цель: уменьшение суммарного объёма приложения, ленивая загрузка страниц,
изменение `basicSetup` и удаление возможностей редактора.

## 3. Диагностика перед правками

1. Зафиксировать базовую линию:

   ```bash
   npm run build
   find build/_app/immutable -type f -name '*.js' -printf '%s %p\n' | sort -rn | head -20
   ```

2. Определить точный состав чанка (без коммита сгенерированных файлов):

   ```bash
   npx vite build --sourcemap
   npx source-map-explorer 'build/_app/immutable/chunks/*.js' --html /tmp/opencode/bundle.html
   ```

   Ожидаемо: `@codemirror/view` — крупнейшая часть, затем `@codemirror/{language,autocomplete,commands}`,
   `@lezer/*`, языковые пакеты.

3. Записать размеры в таблицу выше и использовать их как baseline для проверки результата.

## 4. Основное решение: ручное разбиение CodeMirror по семействам зависимостей

Правка только конфигурации сборки — `vite.config.ts`. Код приложения не меняется.

```ts
/// <reference types="vitest/config" />
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

const codemirrorChunks: Array<[string, RegExp]> = [
	// Ядро редактора: view зависит от state, их лучше держать вместе.
	['codemirror-view', /node_modules\/(?:@codemirror\/view|@codemirror\/state)\//],
	// basicSetup и команды, которые не зависят от языкового слоя.
	['codemirror-features', /node_modules\/(?:codemirror|@codemirror\/(?:commands|search))\//],
	// Языковой слой целиком: пакеты, парсеры Lezer, тема + autocomplete и lint (см. §4.1).
	[
		'codemirror-languages',
		/node_modules\/(?:@codemirror\/(?:language|lang-[^/]+|autocomplete|lint|theme-one-dark)|@lezer\/[^/]+)\//
	]
];

export default defineConfig({
	plugins: [sveltekit()],
	server: {
		port: 1420,
		strictPort: true,
		host: 'localhost'
	},
	test: {
		include: ['src/**/*.{test,spec}.{js,ts}'],
		environment: 'jsdom',
		setupFiles: ['./src/test/setup.ts'],
		server: {
			deps: {
				inline: [/svelte/]
			}
		}
	},
	resolve: {
		conditions: ['browser']
	},
	build: {
		rollupOptions: {
			output: {
				manualChunks(id) {
					if (!id.includes('node_modules')) return;
					for (const [name, pattern] of codemirrorChunks) {
						if (pattern.test(id)) return name;
					}
				}
			}
		}
	}
});
```

Массив называется `codemirrorChunks`, а не `manualChunks`: локальная функция `manualChunks` в
`output` иначе затеняет список правил.

### 4.1. Почему `language`, `autocomplete` и `lint` уехали в группу языков

Первоначальная разбивка (§4 до правки) держала `@codemirror/language`, `autocomplete` и `lint` в
`codemirror-features`. Сборка проходила порог, но Rollup выдавал:

```text
Circular chunk: codemirror-features -> codemirror-languages -> codemirror-features.
```

Граф зависимостей пакетов (`package.json` в `node_modules/@codemirror/*`) объясняет это:

- `@codemirror/{commands,autocomplete}` и `codemirror` (basicSetup) импортируют `@codemirror/language`;
- `@codemirror/lang-{css,html,javascript,xml}` импортируют `@codemirror/autocomplete`, а
  `lang-javascript` — ещё и `@codemirror/lint`;
- `@codemirror/theme-one-dark` импортирует `@codemirror/language`.

То есть между двумя группами есть рёбра в обе стороны, и пока `language`/`autocomplete`/`lint`
стоят в features, цикл неизбежен. Перенос этих трёх пакетов в `codemirror-languages` делает рёбра
однонаправленными: `codemirror-features → codemirror-languages → codemirror-view`.

Почему это должно сработать:

- сейчас все пакеты CodeMirror попадают в один чанк, потому что статически связаны через
  `CodeMirrorEditor.svelte`;
- разбиение по семействам даёт три чанка: 291 908 / 250 884 / 43 935 B после minify;
- ни один из них не пересекает порог 500 kB;
- порядок загрузки и синхронность `import` не меняются, поэтому компонент и тесты не трогаются.

Правила:

- `@codemirror/view` и `@codemirror/state` **не** разносить: они циклически связаны на уровне модулей,
  разнесение даёт предупреждения Rollup о циклических чанках и лишний сетевой запрос.
- Не добавлять в `manualChunks` пакеты вне CodeMirror (`svelte`, `@sveltejs/*`, прикладные модули):
  это увеличит число чанков без пользы для этого предупреждения.
- Не задавать `chunkSizeWarningLimit` в этом шаге.

## 5. Проверка результата

1. `npm run build` — предупреждения быть не должно.
2. Размеры:

   ```bash
   find build/_app/immutable -type f -name '*.js' -printf '%s %p\n' | sort -rn | head -20
   ```

   Критерий: максимальный размер < 500 000 B, имя бывшего чанка `BgkJfDGh.js` исчезает
   (хеши меняются после каждой сборки — ориентироваться на размеры, не на имена).
3. Функциональная проверка в браузере (`npm run dev`):
   - `/xml` и `/json`: подсветка XML/JSON, форматирование, Escape, сохранение размера панели;
   - `/compare`: две панели, подсветка различий, swap;
   - `/share`: вкладка «Содержимое», редактор read-only;
   - `/view`: просмотр загруженного контента, read-only;
   - `/rest`: вкладки Headers/Query/Cookies/Raw и тело запроса, переключение языка;
   - `/wsdl`: XML/Headers/Raw запроса и ответа, `Format` в Raw-ответе.
4. Автотесты:

   ```bash
   npm run test
   npm run check
   ```

5. Desktop:

   ```bash
   npm run tauri dev
   ```

   Проверить загрузку ассетов из `build/` (SPA fallback `index.html`), отсутствие 404 на новых чанках.

### Результат (2026-12-01)

| Чанк | Размер |
| --- | --- |
| `chunks/*` (`codemirror-languages`) | 291 908 B |
| `chunks/*` (`codemirror-view`) | 250 884 B |
| `nodes/6.*.js` | 66 756 B |
| `nodes/10.*.js` | 62 736 B |
| `chunks/CPLcv2Zx.js` | 58 837 B |
| `chunks/*` (`codemirror-features`) | 43 935 B |

- `npm run build` — без предупреждения о размере чанков и без `Circular chunk`.
- Чанк `BgkJfDGh.js` (589 130 B) исчез; суммарный объём JS не изменился.
- `npm run check` — 0 ошибок / 0 предупреждений; `npm run test` — 459 тестов в 33 файлах;
  `cargo test --manifest-path src-tauri/Cargo.toml` — 221 + 1.
- Проверен граф импортов в `build/`: каждый `from "./…js"` и `import("./…js")` указывает на
  существующий файл (49 JS-файлов, 0 битых ссылок).
- Варианты B, C и D не понадобились.

## 6. Если после шага 4 чанк всё ещё > 500 kB

### Вариант B — ленивая загрузка языковых пакетов

`CodeMirrorEditor.svelte` статически импортирует три языковых пакета, хотя конкретной странице нужен
один. Перевести `languageExtension` на динамический импорт и переконфигурировать compartment после
загрузки:

```ts
async function languageExtension(lang: EditorLanguage): Promise<Extension> {
	switch (lang) {
		case 'xml': return (await import('@codemirror/lang-xml')).xml();
		case 'json': return (await import('@codemirror/lang-json')).json();
		case 'html': return (await import('@codemirror/lang-html')).html({ selfClosingTags: true, autoCloseTags: false });
		default: return [];
	}
}
```

Требования к варианту B:

- `languageCompartment` инициализируется пустым расширением, затем переконфигурируется в `onMount`
  и при смене prop `language`; гонку закрывать проверкой актуального `language` после `await`;
- до загрузки языка редактор обязан быть работоспособным (plain text), без мигания фокуса;
- тест `CodeMirrorEditor.test.ts` ждёт загрузку языка (`await Promise.resolve()`/`until`), иначе
  проверка «язык реально дошёл до view» станет ложной;
- проверить, что HTML-пакет грузится только на `/rest`/`/wsdl`/`/view`, XML — на `/xml`, JSON — на `/json`.

### Вариант C — сократить `basicSetup`

`basicSetup` из пакета `codemirror` тянет поиск, автодополнение, lint, folding и т.д. Если
подтверждено, что часть возможностей не используется, заменить его явным набором расширений
(`lineNumbers`, `highlightActiveLine`, `history`, `keymap`, `drawSelection`, …).

Это изменение поведения, поэтому:

- сначала проверить README/AGENTS на требования к редактору;
- не удалять горячие клавиши и подсветку, которыми пользуются страницы;
- выполнять только если варианты A+B не дали результата.

### Вариант D — поднять лимит (не рекомендуется)

```ts
build: { chunkSizeWarningLimit: 700 }
```

Допустим только как временная мера с записью в `AGENTS.md` и отдельной задачей; предупреждение
скрывается, а не устраняется, и регрессия размера перестаёт быть заметной.

## 7. Риски и откат

| Риск | Проявление | Действие |
| --- | --- | --- |
| Циклические чанки | предупреждение Rollup `Circular chunk` | объединить конфликтующие пакеты в один `manualChunks`-ключ |
| Слишком много мелких чанков | рост числа запросов | укрупнить группы, не дробить ниже одного пакета |
| Сломанный импорт в SSR/static | 404 после `npm run build` | проверить `build/_app/immutable/chunks` и `index.html`; откатить `manualChunks` |
| Тесты не видят изменений | зелёный `npm run test` при сломанном редакторе | обязательный ручной smoke по списку из §5 |
| Хеши ассетов | старые имена чанков | не ссылаться на имена в документации и тестах |

Откат — удалить блок `build.rollupOptions` из `vite.config.ts`; приложение и тесты от этого не зависят.

## 8. Порядок выполнения

1. ✅ Снять baseline и заполнить таблицу §1.
2. ✅ Внести `manualChunks` в `vite.config.ts`.
3. ✅ `npm run build`, замерить размеры; пакеты перегруппированы по §4.1 — иначе `Circular chunk`.
4. ✅ `npm run test` и `npm run check`.
5. ⬜ Ручной smoke по §5 в браузере и `npm run tauri dev` — требует живого окна/Wayland.
6. ✅ Порог достигнут на шаге 3: варианты B и C не понадобились, `chunkSizeWarningLimit` не менялся.
7. ✅ Обновить `AGENTS.md` (§2, скрипты сборки): группы `manualChunks`, причина группировки и то,
   что `chunkSizeWarningLimit` не повышается.
8. ✅ Временных отчётов не заводили (`--sourcemap` не запускали); `build/` в git не коммитится.
