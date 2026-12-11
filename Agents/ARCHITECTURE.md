# AnixArt Desktop — архитектура

## Назначение

Нативный GUI-клиент AnixArt для Linux на Rust. Спецификация API и функций: `../../Spec.md`.

## Структура

```
Cargo.toml            # workspace (resolver 2)
shell.nix             # Nix dev-shell: rustc, cargo, clippy, gtk4, libadwaita, mpv, sqlite
crates/anixart-api/   # библиотека: HTTP-клиент, serde-модели, эндпоинты, token store
crates/anixart-parsers/ # извлечение видеопотоков со страниц хостингов (Kodik, Sibnet, AniLibria, …)
apps/anixart-cli/     # консольный клиент для smoke-проверок API
apps/anixart-gui/     # GUI: GTK4 + libadwaita (вход, состояние, мост tokio→GLib)
```

## GUI (`apps/anixart-gui`)

- `main.rs` — `adw::Application`, окно, стек «вход / главное».
- `state.rs` — `AppState` (`Rc<RefCell>`): базовый URL, токен, профиль; `client()`.
- `runtime.rs` — tokio-рантайм; результат передаётся через `async_channel`.
- `api.rs` — асинхронные операции (`login`, `google_login`).
- `google_oauth.rs` — OAuth 2.0 для Google на десктопе: loopback-редирект 127.0.0.1, PKCE S256, обмен кода на `id_token`. Требует `ANIXART_GOOGLE_CLIENT_ID` (OAuth-клиент типа Desktop) и опционально `ANIXART_GOOGLE_CLIENT_SECRET`.
- Google-вход обрабатывает `code=3` (аккаунт не зарегистрирован): форма логина/email → `sign_up_with_google` → подтверждение кода → `auth/verify`. Для этого `ApiError::Api` содержит тело ответа.
- `ui/login.rs` — форма входа с сохранением токена.
- `ui/shell.rs` — окно после входа: `AdwNavigationSplitView` (сайдбар) + `NavigationView` со страницами.
- `ui/home.rs` — сетка релизов (`FilterApi`), карточки с обложкой.
- `ui/search.rs` — поиск релизов с дебаунсом.
- `ui/release.rs` — страница релиза.
- `ui/settings.rs` — тема, базовый URL, выход.
- `ui/episodes.rs` — секция эпизодов на странице релиза (тип → источник → эпизоды).
- `ui/player_page.rs` — страница «Плеер»: видео, выбор качества, перемотка (Scale + ±10 с), фуллскрин, отметка просмотра.
- `mpv.rs` — libmpv render API в `GtkGLArea` (FFI: `mpv_create`, `mpv_render_context_*`), резолвинг GL-функций через dlsym/GLX/EGL. Важно: перед `mpv_create` выставляется `LC_NUMERIC=C` (GTK меняет локаль, libmpv требует C). Демо-проверка: `ANIXART_DEMO_VIDEO=<url> cargo run -p anixart-gui`.
- `ui/bookmarks.rs` — вкладки «История», «Избранное» и списки статусов с постраничной догрузкой.
- `ui/comments.rs` — комментарии к релизу: список с догрузкой, отправка, ответы и голоса.
- `ui/feed.rs` — вкладка «Лента»: персональная и последняя, карточки статей.
- `ui/notifications.rs` — вкладка «Уведомления»; в `shell.rs` раз в минуту опрашивается `notification/count`, рост счётчика показывает `notify-send`.
- `ui/collections.rs` — список коллекций, страница коллекции и диалог-редактор (`CollectionMyApi`).
- `ui/article.rs` — чтение статьи: `ArticleApi`, рендер блоков `ArticleData` (заголовки, параграфы, цитаты, списки, медиа, embed).
- `ui/channels.rs` — список каналов, страница канала, диалог-редактор и загрузка аватара/обложки через `GtkFileDialog` (`ChannelApi`, multipart).
- `ui/profile.rs` — данные аккаунта (`profile/info`), аватар-инициалы, обновление.
- `player.rs` — выбор качества, аргументы mpv (Referer/Cookie), запуск и отметка просмотра (`episode/watch`, `history/add`).
- `images.rs` — асинхронная загрузка обложек в `gdk::Texture` с дисковым кешем (`~/.cache/anixart/images`); `config.rs` — `~/.config/anixart/config.json`.
- Стек: GTK 4.24 + libadwaita 1.10; видео (следующая фаза) — libmpv 2.6.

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
