# Документация

Product source of truth — `README.md` в корне (поведение, критерии приёмки).
Инженерный контракт — `AGENTS.md` в корне (карта файлов, команды, архитектура, ловушки).
Описание релиза — два changelog-файла в корне: `CHANGELOG.md` (русский) и `CHANGELOG.en.md` (английский).
Раздел `## [<версия>]` есть в обоих, заголовки версий совпадают по составу и порядку: из них собирается
двуязычное тело релиза GitHub и `latest.json` (`notes` — английский, `notes_i18n.en` / `notes_i18n.ru` — оба языка).

## Структура

- `features/*.md` — планы и описания фич (REST, WSDL, Share, Global variables, formatter).
- `wsdl/` — план страницы WSDL и снимок интерфейса.
- `assets/screenshots/` — эталонные снимки экранов (не автотесты).
- `adr/` — Architecture Decision Records.
- `refactoring/` — планы декомпозиции крупных модулей (планы, не контракты).

## ADR

0001 — feature-first структура фронтенда: тонкие route-адаптеры, состояние в `features/*/*.svelte.ts`,
переиспользуемое только в `components/`, единственная граница IPC в `services/`, утилиты по доменам.
