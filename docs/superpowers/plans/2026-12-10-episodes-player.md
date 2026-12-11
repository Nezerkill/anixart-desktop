# Episodes & player Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Просмотр аниме из GUI: список озвучек/источников/эпизодов, разрешение видеоссылки парсерами и воспроизведение в mpv с сохранением прогресса.

**Architecture:** `anixart-api` получает `EpisodeApi` и `HistoryApi`. Новый крейт `anixart-parsers` извлекает потоковые URL из страниц видеохостингов (интерфейс `Parser`, диспетчеризация по хосту). GUI добавляет секцию эпизодов на страницу релиза и запускает mpv; встроенный libmpv-плеер — последняя задача.

**Tech Stack:** Rust 1.99, reqwest, serde, regex, libmpv (ffi), GTK4, tokio.

**Spec:** `Spec.md` §9 («Воспроизведение видео»), Приложение A (`EpisodeApi`, `HistoryApi`).

## Global Constraints

- Токен только query-параметром `token`.
- Парсеры не ходят в сеть в тестах: чистые функции извлечения проверяются на сохранённых фрагментах ответов.
- Плеер получает `Referer`, `Cookie`, `User-Agent` исходной страницы.
- Прогресс: `episode/watch|unwatch`, `history/add`.
- Ошибки парсинга показываются пользователю и не роняют приложение.

## Review Focus

- Хост без парсера → понятная ошибка/открытие во внешнем браузере, не паника.
- Изменившаяся разметка хостинга → ошибка `ParserError`, а не пустой URL.
- Пустой список эпизодов/источников → пустое состояние, а не зависание.
- mpv отсутствует в системе → сообщение, не паника.
- Ссылки с истёкшим токеном (403/404) → повторный `episode/target` и только потом ошибка.

---

## File Structure

```
crates/anixart-api/src/models/episode.rs        # TypesResponse, SourcesResponse, EpisodeResponse, EpisodeTargetResponse
crates/anixart-api/src/endpoints/episode.rs      # EpisodeApi
crates/anixart-api/src/endpoints/history.rs      # HistoryApi
crates/anixart-parsers/                         # новый крейт
  src/lib.rs                                    # Parser trait, ParserError, dispatch by host
  src/http.rs                                   # браузерный клиент для страниц хостингов
  src/kodik.rs, sibnet.rs, anilibria.rs, vkvideo.rs, rutube.rs,
  src/mailru.rs, sovetromantica.rs, myvi.rs, allvideo.rs, studiomir.rs, ok.rs
apps/anixart-gui/src/ui/episodes.rs              # секция эпизодов
apps/anixart-gui/src/player.rs                   # запуск mpv / libmpv
```

---

### Task 1: EpisodeApi и HistoryApi

**Files:**
- Create: `crates/anixart-api/src/models/episode.rs`, `endpoints/episode.rs`, `endpoints/history.rs`
- Modify: `client.rs` (метод `post_authed`), `models/mod.rs`, `endpoints/mod.rs`
- Test: `crates/anixart-api/tests/mock_api.rs`

**Interfaces:**
- Produces:
  - `ApiClient::post_authed<T>(&self, path: &str) -> Result<T, ApiError>` — POST без тела с `?token=`.
  - `EpisodeApi<'a>`: `types(release_id)`, `sources(release_id, type_id)`, `episodes(release_id, type_id, source_id, sort)`, `target(release_id, source_id, position)`, `watch(release_id, source_id, position)`, `unwatch(...)`.
  - `HistoryApi<'a>`: `add(release_id, source_id, position)`, `delete(release_id)`, `history(page)`.
  - `TypesResponse { code, types }`, `SourcesResponse { code, sources }`, `EpisodeResponse { code, episodes }`, `EpisodeTargetResponse { code, episode }`.

- [ ] **Step 1: Падающий wiremock-тест:** `GET /episode/1` возвращает `{"code":0,"types":[{"id":1,"name":"AniLibria"}]}`; `EpisodeApi::types(1).await` даёт один тип.
- [ ] **Step 2:** тест → FAIL.
- [ ] **Step 3:** реализовать модели и `EpisodeApi::types/sources/episodes/target`.
- [ ] **Step 4:** тест → PASS; добавить тесты: `target` без токена; `watch` отправляет `POST` с `token`; `history/0` возвращает `PageableResponse<Release>`.
- [ ] **Step 5:** `cargo test -p anixart-api` → PASS.

### Task 2: Крейт парсеров, диспетчеризация и HTTP-помощник

**Files:**
- Create: `crates/anixart-parsers/Cargo.toml`, `src/lib.rs`, `src/http.rs`
- Modify: workspace `Cargo.toml` (members уже покрывает `crates/*`)

**Interfaces:**
- Produces:
  - `pub struct Stream { pub url: String, pub quality: String }`
  - `pub struct ParsedVideo { pub streams: Vec<Stream>, pub cookie: Option<String>, pub referer: Option<String> }`
  - `pub enum ParserError { UnsupportedHost(String), Http(String), Extract(&'static str) }`
  - `pub fn parser_for(url: &str) -> Option<Box<dyn Parser>>`
  - `#[async_trait] pub trait Parser: Send + Sync { fn host_matches(host: &str) -> bool where Self: Sized; async fn parse(&self, url: &str, http: &Http) -> Result<ParsedVideo, ParserError>; }`
  - `http::Http` — `reqwest::Client` с браузерным UA и методами `get_text`, `get_text_with`, `head_location`.

- [ ] **Step 1: Падающий тест** диспетчеризации: `parser_for("https://video.sibnet.ru/shell.php?videoid=1")` → Some, `parser_for("https://unknown.example/x")` → None.
- [ ] **Step 2:** тест → FAIL.
- [ ] **Step 3:** реализовать трейт, `ParserError`, `Http`, диспетчеризацию по таблице хостов из Spec §9.2 (пока с заглушками парсеров, возвращающими `Extract`).
- [ ] **Step 4:** тест → PASS; `cargo test -p anixart-parsers`.

### Task 3: Парсеры Kodik, Sibnet, AniLibria

**Files:**
- Create: `src/kodik.rs`, `src/sibnet.rs`, `src/anilibria.rs`
- Test: inline на сохранённых фрагментах.

**Interfaces:**
- Consumes: `Parser`, `ParsedVideo`, `Http`.
- Produces: `pub struct Kodik`, `Sibnet`, `AniLibria`, реализующие `Parser`.

- [ ] **Step 1: Падающие тесты** извлечения:
  - Kodik: по URL с `d=<hash>` собран запрос `https://kodikres.com/api/video-links?...`; из HTML вида `"360":{"src":"//x/1:360.mp4"},"720":{"src":"//x/1:720:hls:manifest.m3u8"}` извлекаются качества и HLS заменяется на `:hls:manifest.m3u8`.
  - Sibnet: из страницы `src: "/v/123"` извлекается путь.
  - AniLibria: из JSON `{"episodes":[{"hls_720":"https://.../720.m3u8"}]}` извлекаются качества 480/720/1080.
- [ ] **Step 2:** тесты → FAIL.
- [ ] **Step 3:** реализовать чистые функции `extract_*` + `Parser::parse` с реальными запросами.
- [ ] **Step 4:** тесты → PASS.

### Task 4: Парсеры VKVideo, RuTube, MailRu

- [ ] **Step 1: Падающие тесты:** извлечение `files.mp4_720` из JSON VK; `EXT-X-STREAM-INF` из m3u8 RuTube; `videos[{key,url}]` из Mail.ru.
- [ ] **Step 2:** тесты → FAIL.
- [ ] **Step 3:** реализовать парсеры (VK: анонимный токен + `video.get`; RuTube: `api/play/options` + m3u8; MailRu: `+/video/meta` + cookie).
- [ ] **Step 4:** тесты → PASS.

### Task 5: Остальные парсеры и сводный тест диспетчеризации

- [ ] **Step 1:** SovetRomantica, Myvi, Allvideo, StudioMir, OK по Spec §9.2 с тестами извлечения.
- [ ] **Step 2:** тест: каждый известный хост из Spec §9.2 имеет парсер; неизвестный — `UnsupportedHost`.
- [ ] **Step 3:** `cargo test -p anixart-parsers` → PASS.

### Task 6: Секция эпизодов в GUI

**Files:**
- Create: `apps/anixart-gui/src/ui/episodes.rs`
- Modify: `ui/release.rs`, `ui/mod.rs`

**Interfaces:**
- Consumes: `EpisodeApi`.
- Produces: `episodes::section(state: &AppState, release_id: i64) -> gtk::Widget` — три списка (типы → источники → эпизоды) и кнопка «Смотреть».

- [ ] **Step 1:** виджет: `GtkDropDown` типа озвучки, `GtkDropDown` источника, `GtkListBox` эпизодов, кнопка «Смотреть».
- [ ] **Step 2:** при выборе типа грузить источники, при выборе источника — эпизоды; ошибки в `AdwStatusPage`.
- [ ] **Step 3:** встроить секцию на страницу релиза под описанием.
- [ ] **Step 4:** проверка запуском: списки заполняются для релиза с эпизодами.

### Task 7: Запуск mpv и сохранение прогресса

**Files:**
- Create: `apps/anixart-gui/src/player.rs`
- Modify: `ui/episodes.rs`, `Cargo.toml`

**Interfaces:**
- Produces: `player::play(state, episode: &Episode, parsed: &ParsedVideo) -> Result<(), String>`; `player::mark_watched(state, episode)`.

- [ ] **Step 1: Падающий тест** построения аргументов mpv: для `ParsedVideo` с referer/cookie/stream собирается команда `mpv --referrer=... --http-header-fields=... <url>`.
- [ ] **Step 2:** тест → FAIL.
- [ ] **Step 3:** реализовать: `episode/target` → парсер → `std::process::Command::new(mpv)`; по завершении процесса вызвать `episode/watch` и `history/add`.
- [ ] **Step 4:** тест → PASS; проверка запуском на реальном эпизоде (если mpv доступен).
- [ ] **Step 5:** при отсутствии mpv показать диалог с ошибкой.

### Task 8: Встроенный libmpv-плеер (stretch)

- [ ] **Step 1:** проверить `pkg-config --modversion mpv` в dev-shell (2.6).
- [ ] **Step 2:** обёртка `mpv_create`/`mpv_render_context_create` в `player::embedded` с `unsafe`-блоком и `Drop`-освобождением.
- [ ] **Step 3:** `gtk::GLArea` с render-колбэком, отрисовывающим кадр mpv.
- [ ] **Step 4:** проверка запуском: видео отображается в окне; управление пауза/звук/перемотка.

### Task 9: Проверки и документация

- [ ] **Step 1:** `cargo test --workspace` → PASS.
- [ ] **Step 2:** `cargo clippy --workspace --all-targets -- -D warnings` → чисто.
- [ ] **Step 3:** `cargo fmt --all -- --check` → чисто.
- [ ] **Step 4:** Обновить `Agents/ARCHITECTURE.md` и `CHANGELOG.md`.

## Self-Review

- Покрытие Spec §9: цепочка эпизодов, 11 парсеров, плеер, прогресс. Субтитры/дорожки отсутствуют и в мобильном клиенте.
- Оставшиеся вкладки (закладки/лента/профиль) — отдельный план GUI-навигации.
- Риск: разметка хостингов меняется; тесты на фрагментах не заменяют живую проверку.
