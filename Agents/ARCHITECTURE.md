# AnixArt Desktop — архитектура

## Назначение

Нативный GUI-клиент AnixArt для Linux на Rust. Спецификация API и функций: `../Spec.md`.

## Структура

```
Cargo.toml            # workspace (resolver 2)
shell.nix             # Nix dev-shell: rustc, cargo, clippy, gtk4, libadwaita, mpv, ffmpeg-headless
crates/anixart-api/   # библиотека: HTTP-клиент, serde-модели, эндпоинты, token store
crates/anixart-parsers/ # извлечение видеопотоков со страниц хостингов (Kodik, Sibnet, AniLibria, …)
apps/anixart-cli/     # консольный клиент для smoke-проверок API
apps/anixart-gui/     # GUI: GTK4 + libadwaita (вход, состояние, мост tokio→GLib)
```

## GUI (`apps/anixart-gui`)

- `main.rs` — `adw::Application` (`APP_ID = "com.swiftsoft.anixartd"`), `gtk_disable_setlocale` + `LC_NUMERIC=C` до запуска потоков, окно, стек «вход / главное».
- `state.rs` — `AppState` (`Rc<RefCell>`): базовый URL, токен, профиль, `session_epoch`, настройки видео/загрузок; `client()`.
- `runtime.rs` — tokio-рантайм; результат передаётся через `async_channel`.
- `api.rs` — асинхронные операции (`login`, `google_login`, восстановление пароля).
- `google_oauth.rs` — OAuth 2.0 для Google на десктопе: асинхронный loopback-редирект 127.0.0.1 (`tokio::net::TcpListener`, таймаут и отмена), PKCE S256, обмен кода на `id_token`. Требует `ANIXART_GOOGLE_CLIENT_ID` (OAuth-клиент типа Desktop) и опционально `ANIXART_GOOGLE_CLIENT_SECRET`.
- `theme.rs` — встроенные светлые/тёмные темы и генерация палитры через `matugen` поверх системного `gtk.css` (`STYLE_PROVIDER_PRIORITY_USER + 1`).
- `upscale.rs` — нейросетевые пресеты **Anime4K v4 CNN** (`pkgs.anime4k` через `ANIXART_ANIME4K_DIR`: Mode A / A+A / B+B / C+A) + встроенный лёгкий **AMD FSR + CAS** (`~/.cache/anixart/shaders/`, дисковый кеш `mpv` в `~/.cache/anixart/mpv-shader-cache/`).
- `downloads.rs` — менеджер скачивания серий (прямой MP4 и HLS через `ffmpeg -c copy`), индекс `~/.local/share/anixart/downloads.json`, отмена и очистка при завершении.
- `telemetry.rs` — телеметрия AMD GPU (sysfs) и статистика libmpv для оверлея разработчика (`I`/`Ш`).
- `ui/login.rs` — форма входа с сохранением токена.
- `ui/shell.rs` — окно после входа: `AdwNavigationSplitView` (сайдбар) + `NavigationView` со страницами.
- `ui/home.rs` — сетка релизов (`FilterApi`), разделы каталога, карточки с обложкой.
- `ui/search.rs` — выпадающий поиск релизов с дебаунсом.
- `ui/downloads.rs` — выпадающий поповер менеджера загрузок.
- `ui/release.rs` — страница релиза.
- `ui/settings.rs` — темы + Matugen, апскейлинг/deband, загрузки, режим разработчика, базовый URL, выход.
- `ui/episodes.rs` — секция эпизодов на странице релиза (тип → источник → эпизоды + скачивание).
- `ui/player_page.rs` — страница «Плеер»: видео, выбор качества и серий, перемотка (Scale + ±10 с), фуллскрин, PiP (Hyprland), отметка просмотра.
- `mpv.rs` — libmpv render API в `GtkGLArea` (FFI: `mpv_create`, `mpv_render_context_*`), резолвинг GL-функций через dlsym/GLX/EGL. Важно: `LC_NUMERIC=C` выставляется один раз в `main()` до старта потоков и GTK (`gtk_disable_setlocale`). Демо-проверка: `ANIXART_DEMO_VIDEO=<url> cargo run -p anixart-gui`.
- `ui/bookmarks.rs` — вкладки «История», «Избранное» и списки статусов с постраничной догрузкой.
- `ui/comments.rs` — комментарии к релизу: список с догрузкой, отправка, спойлеры, ответы, удаление и голоса.
- `ui/feed.rs` — вкладка «Лента»: персональная и последняя, карточки статей.
- `ui/notifications.rs` — выпадающий поповер «Уведомления»; в `shell.rs` раз в минуту опрашивается `notification/count`, рост счётчика показывает `notify-send`.
- `ui/collections.rs` — список коллекций, страница коллекции и диалог-редактор (`CollectionMyApi`).
- `ui/article.rs` — чтение статьи: `ArticleApi`, рендер блоков `ArticleData` (заголовки, параграфы, цитаты, списки, медиа, embed).
- `ui/channels.rs` — список каналов, страница канала, диалог-редактор и загрузка аватара/обложки через `GtkFileDialog` (`ChannelApi`, multipart).
- `ui/profile.rs` — данные аккаунта (`profile/{id}` / `profile/info`), статистика, динамика, недавние просмотры.
- `images.rs` — асинхронная загрузка обложек в `gdk::Texture` (декодирование через `image`) с дисковым кешем SHA-256 (`~/.cache/anixart/images`, LRU 256 MiB); `config.rs` — `~/.config/anixart/config.json`.
- Стек: GTK 4 + libadwaita + libmpv.

## Слои `anixart-api`

- `client.rs` — `ApiClient`: базовый URL, заголовок `User-Agent`, токен в query, разбор ошибок.
- `models/` — serde-модели: конверт `Response`/`PageableResponse`, auth-DTO, доменные сущности.
- `endpoints/` — типизированные вызовы API (`AuthApi`, `CatalogApi`, `ProfileApi`).
- `store.rs` — хранение токена.
- `error.rs` — единый `ApiError`.

## Текущее состояние (0.1.0)

- Реализованы: `ApiClient`, конверты и ключевые модели, `AuthApi`, `CatalogApi`, `ProfileApi`, `FileTokenStore`, CLI.
- Проверки: `cargo test --workspace` (35 тестов), `cargo clippy --workspace --all-targets -- -D warnings`.
- Живой `GET config/urls` отвечает без аттестационных заголовков; ответ закреплён тестом в `models/catalog.rs`.
- Отклонения от плана: поиск релизов возвращает `ReleaseSearchResponse` (свой список `releases`, не `PageableResponse`), `profile/info` возвращает `ProfileInfoResponse` (без полного `Profile`; полный профиль — `profile/{id}` → `ProfileResponse`).
- Ключи JSON смешанные: большинство полей snake_case, но есть camelCase (`releaseId`, `addedDate`, `sponsorshipExpires`); в моделях используются `rename` + `alias`.
- Ссылочные поля (`release`, `source`, `type`) разбираются через `EntityRef<T>` (объект или числовой id).
- `ApiClient` превращает ответ `code != 0` в `ApiError::Api`; конверт проверяется в одном месте.
- Реальные ответы API лежат в `crates/anixart-api/tests/fixtures/`, разбор проверяется в `tests/live_payloads.rs`.

## Парсеры (`crates/anixart-parsers`)

- `lib.rs` — `Parser` (async trait), `ParsedVideo`, `Stream`, `ParserError`, диспетчеризация `parser_for(url)` по хостам (Spec §9.2).
- `http.rs` — браузерный HTTP-клиент: GET, JSON, cookie из `Set-Cookie`, запрос без редиректов.
- Реализованы все 11 семейств: `kodik.rs`, `sibnet.rs`, `anilibria.rs`, `mailru.rs`, `sovetromantica.rs`, `myvi.rs`, `allvideo.rs`, `studiomir.rs`, `ok.rs`, `rutube.rs`, `vkvideo.rs`. VKVideo работает через embed-страницу VK (`url240…url2160`) как best-effort — точный токен-флоу оригинала обфусцирован.
- Тесты чистых функций извлечения не ходят в сеть.

## Соглашения

- Токен только как query-параметр `token`.
- Имена JSON-полей совпадают с сервером; неизвестные поля игнорируются.
- Базовый URL по умолчанию `https://api-s.anixsekai.com/`.

## Сборка и проверки

```bash
nix-shell --run "cargo build"
nix-shell --run "cargo test --workspace"
nix-shell --run "cargo clippy --workspace -- -D warnings"
```
