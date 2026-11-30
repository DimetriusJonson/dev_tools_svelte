# План: двуязычные заметки релиза (Release draft + `latest.json`)

Статус: план, код не менялся.

Источник требований:

1. Описание релиза (Release draft) должно содержать changelog на английском и русском языках.
2. `latest.json` должен дополнительно содержать `notes_i18n.en` и `notes_i18n.ru`; `notes` остаётся
   основным полем для старых клиентов и плагина. Баннер обновления выбирает язык по текущей локали
   приложения с откатом на `notes`.

## 1. Цель

- Один и тот же раздел версии из changelog публикуется в двух языках:
  - в теле GitHub Release (draft и финальный релиз);
  - в `latest.json`: `notes` (основное поле), `notes_i18n.en`, `notes_i18n.ru`.
- Обновлённый клиент показывает заметки на языке интерфейса; старый клиент, который не знает
  `notes_i18n`, продолжает показывать `notes`.
- Никаких изменений в Rust-бэкенде, схеме SQLite или формате подписи артефактов не требуется.

## 2. Текущее состояние

- `.github/workflows/release.yml`:
  - `preflight` извлекает только русский раздел `## [<version>]` из `CHANGELOG.md` в job-output
    `body` (строки ~140–160);
  - `build` передаёт этот `body` в `tauri-action` как `releaseBody` (строка ~251);
  - `tauri-action` пишет `releaseBody` в `latest.json > notes` и в тело draft-релиза;
  - `manifest` проверяет, что `notes` непустой (строки ~316–325);
  - `publish` повторно извлекает русский раздел из `CHANGELOG.md` и PATCH-ит тело релиза
    (строки ~384–402).
- `CHANGELOG.md` — единственный источник заметок, только на русском.
- `src/lib/services/updater.ts` читает только `update.body` (это `notes` из манифеста).
- `src/lib/components/UpdateBanner.svelte` показывает `state.notes` как plain text.
- `tauri-plugin-updater 2.14.1`:
  - при разборе манифеста игнорирует неизвестные поля (`InnerRemoteRelease` не имеет
    `deny_unknown_fields`), поэтому `notes_i18n` не ломает проверку обновления;
  - сохраняет весь исходный JSON в `Update.rawJson` и отдаёт его во frontend.
    Это единственный поддерживаемый способ получить дополнительное поле without форка плагина.

## 3. Принятые решения

| Вопрос | Решение |
| --- | --- |
| Где хранить два языка | Два файла: `CHANGELOG.md` (русский, существующий) и новый `CHANGELOG.en.md` (английский). Оба обязаны содержать одинаковый набор заголовков `## [...]` в одинаковом порядке. |
| Что попадает в тело релиза | Комбинированный текст: `## English` + английский раздел, затем `## Русский` + русский раздел. Английский первым, как в примере `latest.json`. |
| Что попадает в `latest.json > notes` | Английский раздел (совпадает с `notes_i18n.en`), как в примере из задачи. |
| Что попадает в `notes_i18n` | `{ "en": "<английский раздел>", "ru": "<русский раздел>" }`. |
| Когда патчится `latest.json` | В job `manifest`, после всех четырёх сборок, пока релиз ещё draft. Клиенты не видят промежуточный манифест. |
| Как заменить asset | Удалить старый asset `latest.json` по `asset_id` и загрузить новый через `POST /releases/{id}/assets?name=latest.json`. `gh release upload` не подходит: draft не находится по тегу. |
| Как выбирает язык клиент | `notes_i18n[locale]`, затем `notes_i18n.en`, затем `notes` (`update.body`). Если `notes_i18n` нет — старое поведение. |
| Обратная совместимость | Старые клиенты читают `notes`; он остаётся непустым. Если приоритет — сохранить русский для уже установленных клиентов, достаточно поменять `notes` на `NOTES_RU` в одном месте (см. §7). |
| Локали приложения | Только `en` и `ru`; лишние ключи в `notes_i18n` игнорируются, нестроковые значения отбрасываются. |

## 4. Изменения по файлам

### 4.1. `CHANGELOG.en.md` (новый)

Создать полный английский аналог `CHANGELOG.md`:

- заголовок `# Changelog`;
- вводный абзац о том, что раздел версии обязан существовать до пуша тега и что оба файла должны
  содержать одинаковые заголовки версий;
- переводы всех существующих разделов: `0.3.0`, `0.2.0`, `0.1.0`;
- новый раздел `## [Unreleased]` с записью об этой доработке.

Структура заголовков должна совпадать с русским файлом:

```md
## [Unreleased]
## [0.3.0] — 2026-11-29
## [0.2.0] — 2026-11-26
## [0.1.0] — 2026-11-23
```

### 4.2. `CHANGELOG.md`

- Добавить `## [Unreleased]` с записью о двуязычных заметках.
- Обновить вводный абзац: источник теперь два файла, `CHANGELOG.md` (ru) и
  `CHANGELOG.en.md` (en); `preflight` проверяет наличие раздела версии в обоих и совпадение набора
  версий.
- Не менять существующие разделы 0.1.0–0.3.0.

Пример записи в обоих файлах:

```md
## [Unreleased]

### Изменено

- **Заметки релиза** формируются на английском и русском: тело релиза содержит оба языка, а
  `latest.json` — `notes` (английский) и `notes_i18n.en` / `notes_i18n.ru`; баннер обновления
  выбирает язык интерфейса и откатывается на `notes`, если локализованного текста нет.
```

```md
## [Unreleased]

### Changed

- **Release notes** are bilingual: the release body carries English and Russian, and
  `latest.json` carries `notes` (English) plus `notes_i18n.en` / `notes_i18n.ru`; the update banner
  follows the UI language and falls back to `notes` when a localized text is missing.
```

### 4.3. `.github/workflows/release.yml`

#### 4.3.1. `preflight`: outputs

```yaml
  preflight:
    name: Checks
    runs-on: ubuntu-22.04
    outputs:
      body: ${{ steps.notes.outputs.body }}
      notes_en: ${{ steps.notes.outputs.notes_en }}
      notes_ru: ${{ steps.notes.outputs.notes_ru }}
```

#### 4.3.2. `preflight`: проверка обоих changelog

Заменить шаг `Changelog has the release section`:

```yaml
      - name: Changelog has the release section
        if: startsWith(github.ref, 'refs/tags/')
        run: |
          set -euo pipefail
          version="${GITHUB_REF_NAME#v}"
          for file in CHANGELOG.md CHANGELOG.en.md; do
            if ! grep -qE "^## \[${version//./\\.}\]" "$file"; then
              echo "::error::$file has no '## [$version]' section, so the release would have no description"
              exit 1
            fi
          done
```

Добавить отдельный шаг проверки паритета версий (выполняется и на push в `main`):

```yaml
      - name: Both changelogs list the same versions
        run: |
          set -euo pipefail
          if ! diff -u \
            <(grep -E '^## \[' CHANGELOG.md) \
            <(grep -E '^## \[' CHANGELOG.en.md); then
            echo "::error::CHANGELOG.md and CHANGELOG.en.md must list the same version headings in the same order"
            exit 1
          fi
```

#### 4.3.3. `preflight`: извлечение заметок

Заменить шаг `Release notes for latest.json`:

```yaml
      - name: Release notes for latest.json
        # The release body is bilingual; `notes` in latest.json is the English half,
        # and `notes_i18n` is added by the `manifest` job.
        id: notes
        if: startsWith(github.ref, 'refs/tags/')
        run: |
          set -euo pipefail
          version="$(jq -r '.version' src-tauri/tauri.conf.json)"
          extract() {
            awk -v heading="## [$version]" '
              index($0, heading) == 1 { inside = 1; next }
              inside && /^## / { exit }
              inside { print }
            ' "$1"
          }
          extract CHANGELOG.en.md > notes.en.md
          extract CHANGELOG.md > notes.ru.md
          for file in notes.en.md notes.ru.md; do
            if [ ! -s "$file" ]; then
              echo "::error::$file is empty for '## [$version]'"
              exit 1
            fi
          done
          {
            echo '## English'
            echo
            cat notes.en.md
            echo
            echo '## Русский'
            echo
            cat notes.ru.md
          } > notes.md
          {
            echo 'body<<__RELEASE_NOTES_EOF__'
            cat notes.md
            echo '__RELEASE_NOTES_EOF__'
          } >> "$GITHUB_OUTPUT"
          {
            echo 'notes_en<<__NOTES_EN_EOF__'
            cat notes.en.md
            echo '__NOTES_EN_EOF__'
          } >> "$GITHUB_OUTPUT"
          {
            echo 'notes_ru<<__NOTES_RU_EOF__'
            cat notes.ru.md
            echo '__NOTES_RU_EOF__'
          } >> "$GITHUB_OUTPUT"
```

Важно: шаг остаётся `if: startsWith(github.ref, 'refs/tags/')`. На `workflow_dispatch` outputs
пустые, `build` передаёт пустой `releaseBody`, но релиз не создаётся (`tagName` пустой), поэтому
это безопасно.

#### 4.3.4. `build`: тело draft-релиза

Строка уже передаёт `releaseBody`, но теперь это комбинированный двуязычный текст:

```yaml
          releaseBody: ${{ needs.preflight.outputs.body }}
```

Обновить комментарий: `releaseBody` — двуязычное тело релиза; `latest.json > notes` будет
перезаписан английской половиной в `manifest`, чтобы `notes` оставался однозначным fallback.

#### 4.3.5. `manifest`: зависимость и патч `latest.json`

```yaml
  manifest:
    name: Updater manifest
    needs: [preflight, build]
    if: startsWith(github.ref, 'refs/tags/')
```

После шага `Download latest.json` добавить:

```yaml
      - name: Add bilingual notes to latest.json
        env:
          NOTES_EN: ${{ needs.preflight.outputs.notes_en }}
          NOTES_RU: ${{ needs.preflight.outputs.notes_ru }}
        run: |
          set -euo pipefail
          if [ -z "$NOTES_EN" ] || [ -z "$NOTES_RU" ]; then
            echo "::error::preflight produced no English or Russian release notes"
            exit 1
          fi
          jq --arg en "$NOTES_EN" --arg ru "$NOTES_RU" \
            '.notes = $en | .notes_i18n = {en: $en, ru: $ru}' \
            latest.json > latest.patched.json
          mv latest.patched.json latest.json
          jq -e '.notes | length > 0' latest.json > /dev/null
          jq -e '.notes_i18n.en | length > 0' latest.json > /dev/null
          jq -e '.notes_i18n.ru | length > 0' latest.json > /dev/null
          jq -e '.notes == .notes_i18n.en' latest.json > /dev/null
          echo "latest.json notes: en $(jq -r '.notes_i18n.en | length' latest.json) bytes, ru $(jq -r '.notes_i18n.ru | length' latest.json) bytes"
```

Заменить asset (релиз всё ещё draft, клиенты его не видят):

```yaml
      - name: Replace latest.json with the bilingual manifest
        run: |
          set -euo pipefail
          gh api --method DELETE \
            "repos/$GITHUB_REPOSITORY/releases/assets/${{ steps.release.outputs.asset }}"
          gh api --method POST \
            -H 'Content-Type: application/json' \
            "repos/$GITHUB_REPOSITORY/releases/${{ steps.release.outputs.id }}/assets?name=latest.json" \
            --input latest.json \
            --jq '{name: .name, size: .size, state: .state}'
```

Старую проверку `notes` в шаге `Every platform is signed and reachable` можно оставить как
дополнительную страховку; новые проверки `notes_i18n` уже стоят в шаге патча.

Порядок шагов в `manifest`:

1. `Read the draft release` (существующий).
2. `Download the asset list`.
3. `Download latest.json`.
4. `Add bilingual notes to latest.json`.
5. `Replace latest.json with the bilingual manifest`.
6. `Every platform is signed and reachable`.

#### 4.3.6. `publish`: тело релиза и проверка endpoint

`publish` уже зависит от `manifest`; можно использовать `body` из `preflight`. Добавить
`preflight` в `needs`:

```yaml
  publish:
    name: Publish release
    needs: [manifest, preflight]
    if: startsWith(github.ref, 'refs/tags/')
```

Заменить шаг `Release notes from CHANGELOG.md`:

```yaml
      - name: Release notes from CHANGELOG.md
        env:
          RELEASE_BODY: ${{ needs.preflight.outputs.body }}
        run: |
          set -euo pipefail
          printf '%s' "$RELEASE_BODY" > notes.md
          if [ ! -s notes.md ]; then
            echo "::error::preflight produced no bilingual release body"
            exit 1
          fi
          gh api --method PATCH "repos/$GITHUB_REPOSITORY/releases/$RELEASE_ID" \
            -F body=@notes.md --jq '{tag: .tag_name, notes_bytes: (.body | length)}'
```

В шаге `The updater endpoint resolves` добавить проверки:

```bash
          jq -e '.notes_i18n.en | length > 0' latest.json > /dev/null
          jq -e '.notes_i18n.ru | length > 0' latest.json > /dev/null
          jq -e '.notes == .notes_i18n.en' latest.json > /dev/null
```

Это доказывает, что после публикации endpoint отдаёт именно пропатченный манифест.

### 4.4. Frontend

#### 4.4.1. `src/lib/utils/update.ts`

Добавить тип и две чистые функции:

```ts
/** `notes_i18n` from the updater manifest, keyed by locale. */
export type UpdateNotes = Record<string, string>;

export interface UpdateState {
	phase: UpdatePhase;
	version: string | null;
	/** Manifest `notes`, used as the fallback for every locale. */
	notes: string | null;
	/** Localized release notes from `latest.json > notes_i18n`, when the release provides them. */
	notesI18n: UpdateNotes | null;
	percent: number;
	message: string | null;
}

export const IDLE_UPDATE_STATE: UpdateState = {
	phase: 'idle',
	version: null,
	notes: null,
	notesI18n: null,
	percent: 0,
	message: null
};

/**
 * Sanitizes the extra `notes_i18n` object of the update manifest. The JSON comes from the network,
 * so only non-empty string values are kept; anything else is ignored instead of rendered.
 */
export function normalizeUpdateNotes(value: unknown): UpdateNotes | null {
	if (!value || typeof value !== 'object' || Array.isArray(value)) return null;
	const entries = Object.entries(value as Record<string, unknown>).filter(
		(entry): entry is [string, string] =>
			typeof entry[1] === 'string' && entry[1].trim().length > 0
	);
	return entries.length > 0 ? Object.fromEntries(entries) : null;
}

/**
 * Picks the notes for the active locale, then English, then the manifest's own `notes` field.
 * A release built before `notes_i18n` existed therefore keeps showing its `notes`.
 */
export function localizedUpdateNotes(
	notes: UpdateNotes | null,
	fallback: string | null,
	locale: string
): string | null {
	const exact = notes?.[locale];
	if (typeof exact === 'string' && exact.trim()) return exact;
	const english = notes?.en;
	if (typeof english === 'string' && english.trim()) return english;
	return fallback;
}
```

#### 4.4.2. `src/lib/services/updater.ts`

```ts
import { normalizeUpdateNotes, type UpdateNotes } from '$lib/utils/update';

export interface UpdateAnnouncement {
	handle: UpdateHandle;
	version: string;
	notes: string | null;
	notesI18n: UpdateNotes | null;
	date: string | null;
}

export async function checkForUpdate(): Promise<UpdateAnnouncement | null> {
	const { check } = await import('@tauri-apps/plugin-updater');
	const update = await check({ timeout: CHECK_TIMEOUT_MS });
	if (!update) return null;
	const raw = (update.rawJson ?? {}) as { notes_i18n?: unknown };
	return {
		handle: update,
		version: update.version,
		notes: update.body ?? null,
		notesI18n: normalizeUpdateNotes(raw.notes_i18n),
		date: update.date ?? null
	};
}
```

`rawJson` — штатное поле `Update` в `@tauri-apps/plugin-updater`; оно содержит весь манифест,
включая незнакомые плагину поля.

#### 4.4.3. `src/lib/stores/update.ts`

В `patch` при переходе в `available` добавить `notesI18n`:

```ts
		patch({
			phase: 'available',
			version: update.version,
			notes: update.notes,
			notesI18n: update.notesI18n,
			percent: 0,
			message: null
		});
```

#### 4.4.4. `src/lib/components/UpdateBanner.svelte`

```ts
	import { locale, t } from '$lib/stores/i18n';
	import { isWindowsUserAgent, localizedUpdateNotes } from '$lib/utils/update';

	const notes = $derived(
		localizedUpdateNotes(state.notesI18n, state.notes, $locale)
	);
```

В разметке заменить `state.notes` на `notes`:

```svelte
			{#if available && notes}
				<span class="w-full pl-11 text-xs leading-relaxed text-[var(--text-muted)] line-clamp-3">
					{notes}
				</span>
			{/if}
```

`notes` вычисляется из стора, поэтому смена языка интерфейса обновляет баннер без повторной
проверки обновлений.

### 4.5. Тесты

#### 4.5.1. `src/lib/utils/update.test.ts`

Обновить импорт и ожидание `IDLE_UPDATE_STATE`:

```ts
import {
	classifyUpdateFailure,
	downloadPercent,
	IDLE_UPDATE_STATE,
	isDismissedVersion,
	isUpdateBusy,
	isWindowsUserAgent,
	localizedUpdateNotes,
	normalizeUpdateNotes,
	updateFailureMessage
} from './update';
```

```ts
describe('IDLE_UPDATE_STATE', () => {
	it('is the reset target of every finished or failed run', () => {
		expect(IDLE_UPDATE_STATE).toEqual({
			phase: 'idle',
			version: null,
			notes: null,
			notesI18n: null,
			percent: 0,
			message: null
		});
	});
});
```

Добавить тесты:

```ts
describe('normalizeUpdateNotes', () => {
	it('keeps only non-empty string entries', () => {
		expect(normalizeUpdateNotes({ en: 'English', ru: '  ', de: 42 })).toEqual({ en: 'English' });
	});

	it('rejects arrays, strings and null', () => {
		expect(normalizeUpdateNotes(null)).toBeNull();
		expect(normalizeUpdateNotes('text')).toBeNull();
		expect(normalizeUpdateNotes(['English'])).toBeNull();
	});

	it('answers null when no entry survives', () => {
		expect(normalizeUpdateNotes({ en: ' ', ru: '' })).toBeNull();
	});
});

describe('localizedUpdateNotes', () => {
	const notes = { en: 'English notes', ru: 'Русские заметки' };

	it('prefers the active locale', () => {
		expect(localizedUpdateNotes(notes, 'fallback', 'ru')).toBe('Русские заметки');
	});

	it('falls back to English', () => {
		expect(localizedUpdateNotes(notes, 'fallback', 'de')).toBe('English notes');
	});

	it('falls back to the manifest notes', () => {
		expect(localizedUpdateNotes(null, 'fallback', 'ru')).toBe('fallback');
		expect(localizedUpdateNotes({ ru: ' ' }, 'fallback', 'ru')).toBe('fallback');
	});
});
```

#### 4.5.2. `src/lib/components/UpdateBanner.test.ts` (новый)

Проверить, что баннер показывает локализованный текст и реагирует на смену языка:

```ts
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import UpdateBanner from './UpdateBanner.svelte';
import { setLocale } from '$lib/stores/i18n';
import { IDLE_UPDATE_STATE, updateState } from '$lib/stores/update';

describe('UpdateBanner notes', () => {
	let component: ReturnType<typeof mount> | null = null;

	beforeEach(() => {
		setLocale('en');
		updateState.set(IDLE_UPDATE_STATE);
	});

	afterEach(async () => {
		if (component) await unmount(component);
		component = null;
		updateState.set(IDLE_UPDATE_STATE);
		setLocale('en');
		document.body.innerHTML = '';
	});

	it('shows notes in the active locale and follows a language switch', () => {
		updateState.set({
			phase: 'available',
			version: '1.2.0',
			notes: 'English fallback',
			notesI18n: { en: 'English notes', ru: 'Русские заметки' },
			percent: 0,
			message: null
		});
		component = mount(UpdateBanner, { target: document.body });
		flushSync();
		expect(document.body.textContent).toContain('English notes');

		setLocale('ru');
		flushSync();
		expect(document.body.textContent).toContain('Русские заметки');
		expect(document.body.textContent).not.toContain('English notes');
	});

	it('falls back to the manifest notes when the map has no entry', () => {
		updateState.set({
			...IDLE_UPDATE_STATE,
			phase: 'available',
			version: '1.2.0',
			notes: 'Fallback notes',
			notesI18n: null
		});
		component = mount(UpdateBanner, { target: document.body });
		flushSync();
		expect(document.body.textContent).toContain('Fallback notes');
	});
});
```

Если `unmount` в установленной версии Svelte синхронный, `await` не мешает.

### 4.6. Документация

- `README.md`, раздел «Обновления»:
  - заметки приходят из двух файлов changelog;
  - тело релиза двуязычное;
  - `latest.json` содержит `notes` и `notes_i18n`;
  - баннер выбирает язык по локали и откатывается на `notes`;
  - критерий: переключение языка при открытом баннере меняет текст заметок.
- `README.md`, абзац о релизном workflow (~строка 104): обновить описание извлечения и
  формирования `latest.json`.
- `AGENTS.md`:
  - карта файлов: добавить `CHANGELOG.en.md`;
  - раздел updater: описать `notes_i18n`, патч в `manifest`, удаление/повторную загрузку asset,
    `Update.rawJson`, `normalizeUpdateNotes` / `localizedUpdateNotes`, `UpdateState.notesI18n`;
  - инварианты: `notes == notes_i18n.en`; `notes_i18n` не писать в SQLite и не требовать для
    старых манифестов; не добавлять Rust-команду для чтения заметок;
  - процесс релиза: раздел версии добавляется в оба файла, заголовки версий совпадают.
- `docs/README.md`: указать оба changelog-файла.

## 5. Критерии приёмки

1. На push тега `v<version>` `preflight` падает с понятной ошибкой, если раздел версии отсутствует
   в `CHANGELOG.md` или `CHANGELOG.en.md`, либо если наборы заголовков версий различаются.
2. Тело draft-релиза и финального релиза содержит `## English` и `## Русский` с
   соответствующими разделами.
3. После job `manifest` asset `latest.json` содержит:
   - непустой `notes`;
   - `notes_i18n.en`, равный `notes`;
   - непустой `notes_i18n.ru`;
   - все прежние поля и все четыре платформы без изменений.
4. Опубликованный `releases/latest/download/latest.json` содержит те же `notes` и `notes_i18n`.
5. В desktop-сборке при локали `ru` баннер показывает русский текст, при `en` — английский;
   переключение языка при открытом баннере меняет текст; манифест без `notes_i18n` показывает
   `notes`.
6. `notes_i18n` с нестроковыми/пустыми значениями не ломает баннер и не показывается.
7. `npm run test`, `npm run check`, `npm run build` проходят; Rust-тесты не обязаны меняться, но
   `cargo test` остаётся зелёным.

## 6. Проверка

```bash
npm run test
npm run check
npm run build
cargo fmt --check --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
python3 -c "import yaml; yaml.safe_load(open('.github/workflows/release.yml'))"
```

Локальная проверка извлечения (после создания английского файла):

```bash
version=0.3.0
extract() {
  awk -v heading="## [$version]" '
    index($0, heading) == 1 { inside = 1; next }
    inside && /^## / { exit }
    inside { print }
  ' "$1"
}
extract CHANGELOG.en.md | head
extract CHANGELOG.md | head
diff -u <(grep -E '^## \[' CHANGELOG.md) <(grep -E '^## \[' CHANGELOG.en.md)
```

Проверка патча `latest.json` (локально нужен `jq`; на runner он есть):

```bash
jq --arg en 'English notes' --arg ru 'Русские заметки' \
  '.notes = $en | .notes_i18n = {en: $en, ru: $ru}' /tmp/opencode/latest.json
```

Полная проверка manifest/publish возможна только на реальном теге. До первого релиза:

- прогнать `workflow_dispatch` и убедиться, что `preflight` и `build` зелёные;
- проверить YAML и shell-шаги локально;
- после первого тега проверить тело релиза и `latest.json` вручную.

## 7. Риски и решения

1. **`tauri-action` перезаписывает `latest.json`.** Патч делается в `manifest` после всех сборок.
   Если перезапустить только один `build` после `manifest`, его манифест может потерять
   `notes_i18n`. Решение: при частичном перезапуске перезапускать весь workflow для тега; релиз
   остаётся draft, поэтому клиенты не пострадают.
2. **Окно без `latest.json` между DELETE и POST.** Релиз ещё draft, endpoint
   `releases/latest/download/latest.json` указывает на опубликованный релиз, поэтому окно невидимо
   клиентам. Если POST упал, повторный полный прогон workflow пересоздаст манифест.
3. **Большие job-outputs.** Раздел changelog невелик; при росте можно перейти на
   `actions/upload-artifact` / `download-artifact`. Пока outputs достаточны.
4. **Рассинхронизация переводов.** Шаг `Both changelogs list the same versions` ловит разный набор
   версий; содержание перевода проверяется ревью.
5. **Незнакомый формат `notes_i18n`.** `normalizeUpdateNotes` принимает только объект с непустыми
   строковыми значениями; всё остальное отбрасывается, баннер откатывается на `notes`.
6. **Будущая версия плагина.** `Update.rawJson` — документированное поле; если оно изменится,
   обновить `services/updater.ts` и тесты. Отсутствие `notes_i18n` не ломает обновление.
7. **`notes` на английском для старых русских клиентов.** Это следствие примера из задачи. Если
   важнее сохранить русский fallback для уже установленных версий, в `manifest` заменить
   `.notes = $en` на `.notes = $ru`; новый клиент всё равно выберет язык через `notes_i18n`.

## 8. Вне рамок

- Добавление локалей сверх `en`/`ru`.
- Автоматический перевод changelog.
- Изменение Rust-плагина updater, подписи артефактов или матрицы сборки.
- Преобразование Markdown в plain text для баннера: текущее поведение (заметки показываются как
  текст) сохраняется.
- Изменение схемы SQLite или сохранение заметок в `app_settings`.

## 9. Чек-лист выпуска после внедрения

1. Добавить раздел `## [<version>] — <date>` в `CHANGELOG.md` и `CHANGELOG.en.md` (или
   переименовать `[Unreleased]`).
2. Поднять версию в `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`.
3. Убедиться, что заголовки версий в двух changelog совпадают.
4. Закоммитить, поставить тег `v<version>`, запушить.
5. После публикации проверить:
   - тело релиза содержит оба языка;
   - `latest.json` содержит `notes` и `notes_i18n.en`/`notes_i18n.ru`;
   - баннер в приложении показывает заметки на языке интерфейса.
