# PinShot

[English](#english) | [Русский](#русский)

**PinShot** — нативная утилита в системном трее Windows (на Rust) для работы со снимками `Win+Shift+S`: мгновенно определяет активное окно и домен сайта в браузере, переименовывает скриншоты по настраиваемому шаблону (`{site}_{date}` и др.), раскладывает их по папкам приложений, защищает приватные окна (банки, Госуслуги, менеджеры паролей, Инкогнито) и позволяет быстро добавить аннотации, размытие и сплошную закраску.

- **Скачать готовую сборку (`.zip` / `.exe`):** [GitHub Releases](https://github.com/88888x88888x88888-ops/pinshot/releases/latest)

---

## Русский

![Настройки PinShot — шаблоны имён (RU)](assets/screenshot-settings-ru.png)

![Приватные окна и исключения PinShot (RU)](assets/screenshot-privacy-ru.png)

![Редактор аннотаций PinShot](assets/screenshot-editor-ru.png)

### Возможности
- **Шаблоны имён и определение сайта:** по умолчанию `{site}_{date}` (`github.com_2026-12-08.png`; для десктопных приложений — имя программы). Готовые пресеты (`{site}_{date}`, `{site}_{date}_{time}`, `{date}_{site}`, `{app}__{title}`), конструктор из кликабельных заготовок (`{site}`, `{date}`, `{time}`, `{datetime}`, `{app}`, `{title}`, `{year}`, `{month}`, `{day}`, `/` для подпапок) и живой предпросмотр. При нескольких снимках подряд автоматически добавляет `_2`, `_3`, ...
- **Мгновенный захват окна до «Ножниц» (`SetWinEventHook`):** фиксирует окно, вкладку и домен сайта (через встроенный Windows UI Automation без расширений для браузера) в момент переключения — до того, как `Win+Shift+S` заберёт фокус.
- **Приватные окна и исключения:**
  - Встроенный пресет (вкл/выкл одной галочкой): популярные банки (Сбер, Т-Банк/Тинькофф, Альфа, ВТБ, Ozon/Яндекс Банк, Райффайзен, Газпромбанк, Совкомбанк и др.), Госуслуги, менеджеры паролей (`KeePass`, `1Password`, `Bitwarden` и др.), окна `Инкогнито / InPrivate`.
  - Свой список правил (домен, процесс `proc:...`, заголовок) + кнопка «Из недавнего».
  - При первом снимке приватного окна всплывает диалог выбора политики (оставлять только в буфере или дополнительно удалять автосохранение «Ножниц» Windows, показывать короткий тост или работать бесшумно) — выбор запоминается и всегда доступен в *Настройки → Приватность*.
- **Папки по приложениям и сайтам:** отдельные правила маршрутизации «приложение / сайт → своя папка» плюс автоподпапки через `/` в шаблоне имени.
- **Быстрый редактор аннотаций:**
  - `1` Стрелка, `2` Линия (`Shift` — ровно), `3` Рамка, `4` Овал, `5` Маркер, `6` Размытие (пикселизация), `7` Шаги 1-2-3, `8` Текст, `9` **Сплошная закраска (Redact)** для необратимого скрытия секретов.
  - 7 цветов (включая чёрный Ink Black для закраски), 3 толщины (`S / M / L`), `Ctrl+Z` / `Ctrl+Y`.
  - **Сохранение (`Ctrl+S`) и перезапись оригинала (`Ctrl+Shift+S`):** по умолчанию сохраняет копию `name_annotated.png` рядом с оригиналом и копирует результат в буфер обмена; переключатель **«Заменить»** (и опция в настройках редактора) позволяет атомарно перезаписывать исходный файл, не оставляя незамазанный оригинал на диске.
- **Стандарт Windows:** полупрозрачное оформление Windows Acrylic (Frosted Glass), двуязычный интерфейс `RU | EN`, автозапуск с Windows, встроенное обновление через GitHub Releases, резервная копия конфига `config.ini.bak`, защита от повторного запуска и восстановление иконки трея.

### Сборка и тесты
```powershell
cargo test
cargo build --release
```

### Обратная связь и другие проекты

Утилита бесплатна и с открытым исходным кодом:

- Поставьте звезду (`★ Star`) этому репозиторию — это помогает другим пользователям найти утилиту.
- Загляните в наш общий каталог релизов: [88888x88888x88888-ops/apps-catalog](https://github.com/88888x88888x88888-ops/apps-catalog) ([Веб-витрина](https://88888x88888x88888-ops.github.io/apps-catalog/))
- Нашли баг или есть идея для новой функции? Создайте [Issue](https://github.com/88888x88888x88888-ops/pinshot/issues).

---

## English

![PinShot Settings — Filename Templates (EN)](assets/screenshot-settings-en.png)

![PinShot Privacy & Exclusions (EN)](assets/screenshot-privacy-en.png)

### Download
- **Latest release (`.zip` / `.exe`):** [GitHub Releases](https://github.com/88888x88888x88888-ops/pinshot/releases/latest)

### Features
- **Configurable filename templates & browser site detection:** defaults to `{site}_{date}` (`github.com_2026-12-08.png`, falling back to app name for desktop apps). Includes one-click presets (`{site}_{date}`, `{site}_{date}_{time}`, `{date}_{site}`, `{app}__{title}`), clickable token chips (`{site}`, `{date}`, `{time}`, `{datetime}`, `{app}`, `{title}`, `{year}`, `{month}`, `{day}`, `/` for subfolders), live preview, and automatic `_2`, `_3` collision numbering.
- **Zero-latency window tracking (`SetWinEventHook` + UI Automation):** captures the active window, tab title, and browser domain natively (no browser extensions) before `Win+Shift+S` steals focus.
- **Private windows & exclusions:**
  - Built-in preset (one toggle): major banks, government portals, password managers (`KeePass`, `1Password`, `Bitwarden`, etc.), and `Incognito / InPrivate` windows.
  - Custom exclusion rules (domain, `proc:...`, title keyword) + **"From recent"** window picker.
  - First-use modal lets you choose whether to keep captures clipboard-only or also remove Windows Snipping Tool's auto-saved file, with optional toast or silent mode — saved automatically and editable anytime in *Settings → Privacy*.
- **Per-app & per-site output folders:** route captures from specific apps or domains into dedicated folders, plus template subfolders via `/`.
- **Quick annotation editor:**
  - `1` Arrow, `2` Line (`Shift` to snap), `3` Box, `4` Oval, `5` Highlighter, `6` Pixelate Blur, `7` Step badges, `8` Text labels, `9` **Solid Redact** for irreversible blackout.
  - 7 colors (including Ink Black), 3 fine stroke weights (`S / M / L`), `Ctrl+Z` / `Ctrl+Y`.
  - **Save (`Ctrl+S`) or Overwrite original (`Ctrl+Shift+S`):** keep originals untouched alongside `<name>_annotated.png`, or enable **Replace** to atomically overwrite the source file after redacting sensitive data — always copying the final image to the clipboard.
- **Windows essentials:** Frosted Translucent Acrylic UI, `RU | EN` interface, Start with Windows, built-in GitHub Releases updater, `config.ini.bak` recovery, Single Instance guard & `TaskbarCreated` tray recovery.

### Feedback & Other Projects

- Give this repository a `★ Star` to help others discover the utility.
- Explore our catalog of other free releases: [88888x88888x88888-ops/apps-catalog](https://github.com/88888x88888x88888-ops/apps-catalog)
- Found a bug or have a feature idea? Open an [Issue](https://github.com/88888x88888x88888-ops/pinshot/issues).
