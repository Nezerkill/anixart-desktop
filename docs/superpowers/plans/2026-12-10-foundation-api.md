# Foundation & API core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Рабочее Rust-ядро, умеющее авторизоваться в AnixArt API, хранить токен и читать каталог/профиль через CLI.

**Architecture:** Cargo-workspace: `anixart-api` (HTTP-клиент, serde-модели, эндпоинты) и `anixart-cli` (тонкий клиент на clap). Сборка через Nix dev-shell. Сеть — `reqwest` (rustls), async `tokio`, ошибки `thiserror`.

**Tech Stack:** Rust 1.99 (Nix), reqwest, serde/serde_json, tokio, thiserror, url, clap, wiremock (тесты).

**Spec:** `Spec.md` (разделы 4–7, Приложение A/B).

## Global Constraints

- Базовый URL по умолчанию: `https://api-s.anixsekai.com/`; переопределяется конфигом/переменной окружения.
- Токен передаётся только query-параметром `token`, никогда заголовком.
- JSON-поля сохраняют имена с сервера: snake_case, но `profileToken` — camelCase.
- Неизвестные JSON-поля игнорируются.
- Коды ответа: 0 успех, 1 ошибка, 402 бан, 403 перманентный бан.
- Проект не в git: шаги «commit» не выполняются (VCS добавляется только по запросу).
- Документация для агентов: `Agents/` и `CHANGELOG.md` поддерживаются в актуальном состоянии.

## Review Focus

- Пустой/битый JSON от сервера → внятная ошибка, не паника.
- HTTP 200 с `code != 0` → доменная ошибка, а не «успех».
- Неверный `token`/просроченная сессия → ошибка без потери сохранённого токена.
- Base URL без завершающего `/` или невалидный → нормализация/понятная ошибка.
- Неизвестные поля и новые типы уведомлений → десериализация не падает.

---

## File Structure

```
Cargo.toml                       # workspace
shell.nix                        # Nix dev-shell: rustc, cargo, pkg-config
CHANGELOG.md
Agents/ARCHITECTURE.md
crates/anixart-api/
  Cargo.toml
  src/lib.rs                     # public re-exports
  src/error.rs                   # ApiError
  src/client.rs                  # ApiClient, base URL, headers, token
  src/models/mod.rs              # envelope + domain models
  src/models/envelope.rs         # Response, PageableResponse
  src/models/auth.rs             # auth DTO
  src/models/domain.rs           # ProfileToken, Profile, Release, Episode, Type, Source
  src/endpoints/mod.rs
  src/endpoints/auth.rs          # AuthApi
  src/endpoints/catalog.rs       # ReleaseApi/Search/Filter/Related/Type/Config
  src/endpoints/profile.rs       # ProfileApi
  tests/mock_api.rs              # wiremock integration tests
apps/anixart-cli/
  Cargo.toml
  src/main.rs                    # clap: login, profile, release, search
```

---

### Task 1: Workspace scaffold, dev-shell, project docs

**Files:**
- Create: `Cargo.toml`, `shell.nix`, `CHANGELOG.md`, `Agents/ARCHITECTURE.md`, `crates/anixart-api/Cargo.toml`, `crates/anixart-api/src/lib.rs`, `apps/anixart-cli/Cargo.toml`, `apps/anixart-cli/src/main.rs`

**Interfaces:**
- Produces: workspace members `anixart-api`, `anixart-cli`; `anixart_api::VERSION` const.

- [ ] **Step 1:** Создать `shell.nix` с `rustc cargo pkg-config` (+ позже gtk4/mpv для GUI).
- [ ] **Step 2:** Создать workspace `Cargo.toml` с `members = ["crates/*", "apps/*"]`, `resolver = "2"`.
- [ ] **Step 3:** Создать пустые крейты; `lib.rs` с `pub const VERSION: &str = env!("CARGO_PKG_VERSION");`.
- [ ] **Step 4:** Проверить сборку: `nix-shell --run "cargo build"` → success.
- [ ] **Step 5:** Записать `CHANGELOG.md` (0.1.0) и `Agents/ARCHITECTURE.md` (слои, пути, как собирать).

### Task 2: ApiError and ApiClient core

**Files:**
- Create: `crates/anixart-api/src/error.rs`, `crates/anixart-api/src/client.rs`
- Modify: `crates/anixart-api/src/lib.rs`
- Test: `crates/anixart-api/src/client.rs` (`#[cfg(test)]`)

**Interfaces:**
- Produces:
  - `pub enum ApiError { Http(reqwest::Error), Status { status: u16, body: String }, Api { code: i32 }, Json(serde_json::Error), Url(url::ParseError), Io(std::io::Error) }` + `impl std::error::Error`.
  - `pub struct ApiClient { http: reqwest::Client, base_url: url::Url, token: Option<String> }`
  - `ApiClient::new(base_url: &str) -> Result<Self, ApiError>` (нормализует завершающий `/`)
  - `ApiClient::with_token(self, token: impl Into<String>) -> Self`
  - `ApiClient::base_url(&self) -> &url::Url`
  - `ApiClient::token(&self) -> Option<&str>`
  - `async fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T, ApiError>`
  - `async fn get_authed<T>(&self, path: &str, query: &[(&str, &str)]) -> Result<T, ApiError>` (добавляет `token`, ошибка `ApiError::Api{code:401}` если токена нет)
  - `async fn post_form<T, B: Serialize>(&self, path: &str, body: &B) -> Result<T, ApiError>`
  - `async fn post_form_authed<T, B>(&self, path: &str, body: &B) -> Result<T, ApiError>`
  - `fn user_agent() -> String` → `AnixartApp/10.5-26101718 (Linux desktop; ...; ru)`.

- [ ] **Step 1: Написать падающий тест** нормализации base URL:
```rust
#[test]
fn base_url_gets_trailing_slash() {
    let c = ApiClient::new("https://api-s.anixsekai.com").unwrap();
    assert_eq!(c.base_url().as_str(), "https://api-s.anixsekai.com/");
}
#[test]
fn invalid_base_url_is_error() {
    assert!(ApiClient::new("not a url").is_err());
}
```
- [ ] **Step 2:** `nix-shell --run "cargo test -p anixart-api base_url"` → FAIL (не объявлено).
- [ ] **Step 3:** Реализовать `ApiError` и `ApiClient::new/with_token/base_url/token`.
- [ ] **Step 4:** Тесты → PASS.
- [ ] **Step 5:** Добавить `get`/`post_form` + `get_authed`/`post_form_authed` (токен в query, UA-заголовок, разбор non-2xx в `ApiError::Status`, JSON в `ApiError::Json`).
- [ ] **Step 6:** `nix-shell --run "cargo test -p anixart-api"` → PASS.

### Task 3: Response envelope models

**Files:**
- Create: `crates/anixart-api/src/models/envelope.rs`, `crates/anixart-api/src/models/mod.rs`
- Test: inline.

**Interfaces:**
- Produces:
  - `pub struct Response { pub code: i32 }` c константами `SUCCESSFUL=0`, `FAILED=1`, `BANNED=402`, `PERM_BANNED=403`, методами `is_success/is_failed/is_perm_banned`.
  - `pub struct PageableResponse<T> { pub code: i32, pub content: Vec<T>, pub total_count: i64, pub total_page_count: i32, pub current_page: i32 }`.

- [ ] **Step 1: Падающий тест** десериализации:
```rust
let r: PageableResponse<i32> = serde_json::from_str(r#"{"code":0,"content":[1,2],"total_count":2,"total_page_count":1,"current_page":0}"#).unwrap();
assert_eq!(r.content, vec![1,2]);
assert!(r.is_success());
```
- [ ] **Step 2:** запустить → FAIL.
- [ ] **Step 3:** реализовать типы (`#[serde(default)]` для списка и счётчиков, `#[serde(ignore unknown)]` через свойство serde по умолчанию).
- [ ] **Step 4:** тест → PASS.
- [ ] **Step 5:** тест «лишние поля игнорируются» → PASS.

### Task 4: Auth DTOs and AuthApi

**Files:**
- Create: `crates/anixart-api/src/models/auth.rs`, `crates/anixart-api/src/endpoints/auth.rs`
- Modify: `endpoints/mod.rs`, `models/mod.rs`

**Interfaces:**
- Consumes: `ApiClient`, `Response`.
- Produces:
  - `pub struct ProfileToken { pub id: i64, pub token: String }`
  - `pub struct SignInResponse { pub code: i32, pub profile: Option<Profile>, pub profile_token: Option<ProfileToken> }` с `#[serde(rename="profileToken")]`.
  - `pub struct CheckLoginResponse { pub code: i32, pub available: bool, pub suggested_logins: Vec<String> }`
  - `pub struct CodeInputResponse { pub code_length: Option<i32>, pub code_time_left: Option<i64> }`
  - `pub struct AuthApi<'a> { client: &'a ApiClient }`:
    - `async fn sign_in(&self, login: &str, password: &str) -> Result<SignInResponse, ApiError>`
    - `async fn check_login(&self, login: &str) -> Result<CheckLoginResponse, ApiError>`
    - `async fn sign_up(&self, login: &str, email: &str, password: &str) -> Result<SignUpResponse, ApiError>`
    - `async fn verify(&self, form: &VerifyForm) -> Result<VerifyResponse, ApiError>`
    - `async fn resend(&self, form: &ResendForm) -> Result<ResendResponse, ApiError>`
    - `async fn restore(&self, data: &str) -> Result<RestoreResponse, ApiError>`
    - `async fn restore_verify(&self, data: &str, password: &str, hash: &str, code: &str) -> Result<RestoreVerifyResponse, ApiError>`

- [ ] **Step 1: Падающий тест** сериализации формы и ключей:
```rust
#[test]
fn profile_token_key_is_camel_case() {
    let r: SignInResponse = serde_json::from_str(r#"{"code":0,"profileToken":{"id":1,"token":"abc"}}"#).unwrap();
    assert_eq!(r.profile_token.unwrap().token, "abc");
}
#[test]
fn code_fields_are_snake_case() {
    let r: CodeInputResponse = serde_json::from_str(r#"{"code_length":5,"code_time_left":60}"#).unwrap();
    assert_eq!(r.code_length, Some(5));
}
```
- [ ] **Step 2:** тесты → FAIL.
- [ ] **Step 3:** реализовать DTO и `AuthApi` (пути: `auth/signIn`, `auth/checkLogin`, `auth/signUp`, `auth/verify`, `auth/resend`, `auth/restore`, `auth/restore/verify`; form-urlencoded; `X-Long-Code: 1` на signUp/resend/restore).
- [ ] **Step 4:** тесты → PASS.

### Task 5: Core domain models

**Files:**
- Create: `crates/anixart-api/src/models/domain.rs`

**Interfaces:**
- Produces: `Profile { id, login, avatar, status, privilege_level, rating_score, is_guest }`, `ProfileToken`, `Release { id, title_ru, title_original, image, status_id, type_id, year, rating, votes, episodes_total }`, `Episode { id, name, url, quality, position, is_watched, playback_position }`, `Type { id, name, workers, is_sub, episodes_count }`, `Source { id, name, quality, episodes_count }`; все — `#[serde(default)]`, неизвестные поля игнорируются.

- [ ] **Step 1: Падающие тесты** десериализации реальных фрагментов JSON (поля взять из `Spec.md`, Приложение B) для `Profile`, `Release`, `Episode`.
- [ ] **Step 2:** тесты → FAIL.
- [ ] **Step 3:** реализовать структуры с `#[serde(rename = "...")]` для snake_case-полей и `Option<T>`/`#[serde(default)]` для необязательных.
- [ ] **Step 4:** тесты → PASS, включая тест «неизвестное поле не ломает парсинг».

### Task 6: Catalog and profile endpoints

**Files:**
- Create: `crates/anixart-api/src/endpoints/catalog.rs`, `crates/anixart-api/src/endpoints/profile.rs`

**Interfaces:**
- Produces:
  - `CatalogApi<'a>`: `release(&self, id: i64) -> Result<ReleaseResponse, ApiError>` (`GET release/{id}?token=`), `search_releases(&self, q: &str, page: u32) -> Result<PageableResponse<Release>, ApiError>` (`POST search/releases/{page}` JSON), `related(&self, id: i64, page: u32) -> Result<PageableResponse<Release>, ApiError>` (`GET related/{id}/{page}` + `API-Version: v2`), `types(&self) -> Result<TypeResponse, ApiError>` (`GET type/all`), `config_urls(&self) -> Result<ConfigUrlsResponse, ApiError>` (`GET config/urls?version_code=...`).
  - `ProfileApi<'a>`: `info(&self) -> Result<ProfileResponse, ApiError>` (`GET profile/info?token=`).
  - `pub struct ReleaseResponse { code, release }`, `TypeResponse`, `ConfigUrlsResponse { api_urls, editor_url, static_domain, ... }`.

- [ ] **Step 1: Падающий wiremock-тест**: сервер на `127.0.0.1:0` отвечает на `/release/1?token=t` JSON; клиент с base URL сервера возвращает `Release`.
- [ ] **Step 2:** тест → FAIL.
- [ ] **Step 3:** реализовать `CatalogApi::release` и `ProfileApi::info`.
- [ ] **Step 4:** тест → PASS; дополнительно проверить, что запрос ушёл с `token=t` в query.

### Task 7: Token store and CLI

**Files:**
- Create: `crates/anixart-api/src/store.rs`, `apps/anixart-cli/src/main.rs`
- Modify: `lib.rs`, `apps/anixart-cli/Cargo.toml`

**Interfaces:**
- Produces: `pub trait TokenStore { fn load(&self) -> Result<Option<String>, ApiError>; fn save(&self, token: &str) -> Result<(), ApiError>; fn clear(&self) -> Result<(), ApiError>; }` и `FileTokenStore::new(path: PathBuf)` (права 0600).
- CLI: `anixart-cli --base-url URL login --login L --password P | profile | release ID | search QUERY`; токен в `${XDG_CONFIG_HOME:-~/.config}/anixart/token`.

- [ ] **Step 1: Падающий тест** `FileTokenStore` (save/load/clear, права 0600 во временной директории).
- [ ] **Step 2:** тест → FAIL.
- [ ] **Step 3:** реализовать store и CLI (clap derive; `login` сохраняет `profileToken.token`).
- [ ] **Step 4:** тест → PASS; `nix-shell --run "cargo run -p anixart-cli -- --help"` → список команд.
- [ ] **Step 5:** smoke: `cargo run -p anixart-cli -- search naruto` против реального API (если сеть доступна) — вывод списка релизов.

### Task 8: Final integration tests and docs

**Files:**
- Test: `crates/anixart-api/tests/mock_api.rs`
- Modify: `Agents/ARCHITECTURE.md`, `CHANGELOG.md`

- [ ] **Step 1:** Wiremock-тесты: (a) UA-заголовок соответствует формату; (b) `token` в query; (c) HTTP 500 → `ApiError::Status`; (d) `code=403` → доменная ошибка; (e) пагинация.
- [ ] **Step 2:** `nix-shell --run "cargo test --workspace"` → все PASS.
- [ ] **Step 3:** `nix-shell --run "cargo clippy --workspace -- -D warnings"` → без предупреждений.
- [ ] **Step 4:** Обновить `Agents/ARCHITECTURE.md` (слои, где что лежит) и `CHANGELOG.md`.

## Self-Review

- Покрытие Spec: сеть (§4), auth (§5), каталог/профиль (§6–7), модели (§7). GUI, плеер, уведомления и статьи вынесены в следующие планы.
- Не покрыто намеренно: GUI (план 2), плеер (план 3), социальные функции и контент (план 4), интеграции/упаковка (план 5).
- Риск: аттестационные заголовки (`Sign`, `X-Media-Session`, `X-Codec-Profile`) не воспроизводятся; проверка их обязательности вынесена в отдельный эксперимент.
