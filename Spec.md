# AnixArt для Linux на Rust — спецификация

**Версия документа:** 1.0
**Источник:** `anixart.apk` — Android-клиент AnixArt `com.swiftsoft.anixartd`, versionName **10.5**, versionCode **26101718** (minSdk 23, targetSdk 37).
**Метод:** декомпиляция jadx 1.5.7 → `/tmp/opencode/anixart-src`, извлечение Retrofit-интерфейсов, DTO и пользовательских сценариев.
**Цель:** нативный GUI-клиент для Linux на Rust с той же авторизацией и функциональностью, что в мобильном клиенте.

---

## 1. Обзор приложения

AnixArt — клиент аниме-трекера и социальной платформы:

- каталог аниме (типы, страны, статусы, жанры, расписание, топы, рекомендации);
- страница релиза: описание, эпизоды, озвучки/источники, оценки, комментарии, коллекции, бейджи, стриминговые платформы;
- просмотр эпизодов: собственный плеер (Media3/ExoPlayer), WebView-плеер и внешние плееры, 11 нативных парсеров видеохостингов;
- закладки и списки (6 статусов + избранное + история), импорт Shikimori, экспорт CSV/TXT;
- социальные функции: профили, друзья, комментарии, лента, каналы и статьи (с собственным редактором);
- уведомления (FCM/AppMetrica), диплинки `anixart://` и `https://<host>/...`;
- монетизация и модерация: реклама Yandex, подписки, жалобы, ограничения (enforcement), бейджи.

Для Rust-клиента это означает: **REST API полностью переносим**, а платформенные вещи (FCM-пуш, Android-интенты, установка APK, WebView-редактор) нужно заменить эквивалентами или опустить.

---

## 2. Методология и материалы

| Материал | Где |
|---|---|
| Декомпилированный исходник | `/tmp/opencode/anixart-src` (168 МБ, пакет `com.swiftsoft.anixartd`) |
| Полный инвентарь эндпоинтов | `/tmp/opencode/api-endpoints.md` (и Приложение A этого документа) |
| Инвентарь моделей | `/tmp/opencode/models-inventory.md` (и Приложение B) |
| Отчёты исследований | `/tmp/opencode/notes/{network,auth,features,player,integrations}.md` |

Особенности дерева:

- Приложение собрано с R8 и обфускацией **LSParanoid** (строки зашифрованы, имена методов перемешаны). Читаемые имена сохранились у библиотек и у DTO/интерфейсов API.
- Из ~18 000 классов 120 не декомпилировались; **ни один файл из `network/api`, `network/request`, `network/response` или `database/entity` не затронут**.
- Часть строковых констант (URL, заголовки, ключи настроек) восстановлена реверсом декодера LSParanoid; в документе они помечены как «декодировано».

---

## 3. Архитектура мобильного клиента

- **Паттерн:** MVP (Moxy) + Epoxy-контроллеры + Hilt DI + Retrofit/Jackson/RxJava2.
- **Навигация:** `MainActivity` — почти единственный хост экранов через `FragNavController` (5 корневых вкладок), `AuthActivity` — хост входа, `StartActivity` — splash/роутер диплинков.
- **Слои:** `ui/**` → `presentation/**` (presenter) → `repository/**` → `network/api/**` (Retrofit) + `database/**` (Room).
- **Событийная шина:** 119 мелких классов событий (`utils/events/*`), обрабатываемых `MainActivity`.
- Каждый экран имеет presenter, repository и Retrofit-интерфейс.

Для Rust-клиента архитектуру имеет смысл повторить в виде слоёв: `api` (HTTP-клиент) → `domain` (сервисы) → `ui` (экраны/состояние), с локальной БД (SQLite) для кеша и истории.

---

## 4. Сетевое взаимодействие

### 4.1 Базовый URL

- Значение по умолчанию: `https://api-s.anixsekai.com/`.
- При старте URL определяется динамически (`ChainedNetFetcher`):
  1. гонка источников: Firebase Remote Config и `GET config/urls`;
  2. если оба не ответили — `https://anixhelper.github.io/pages/urls.json` (JSON по странам, ключ страны из `TelephonyManager`, иначе `default`);
  3. каждый кандидат проходит health-check, берётся первый рабочий;
  4. выбранный URL сохраняется в настройку `API_BASE_URL`; при ошибке выполняется откат к значению по умолчанию.
- OkHttp-интерсептор на каждом запросе переписывает scheme/host/port на текущее значение `API_BASE_URL` (путь и query сохраняются).
- Флаги с сервера: `should_use_mirror_urls`, доступность OAuth-провайдеров (Google/Telegram/VK/Yandex), `consent_required`.
- Зеркала изображений: при `SHOULD_USE_MIRROR_URLS` домен `anixmirai.com`/`static.anixart.tv` заменяется на `mirror.<host>` или `mirror-<label>.<host>`.
- Прочие константы: `BASE_URL = https://anixart-app.com/` (диплинки), `STATIC_DOMAIN = anixmirai.com` (CDN).

**Требование к Rust-клиенту:** base URL должен быть конфигурируемым и проверяемым (health-check), с зеркалами и откатом.

### 4.2 HTTP-заголовки

Основной интерсептор добавляет к каждому API-запросу:

| Заголовок | Значение |
|---|---|
| `User-Agent` | `AnixartApp/<versionName>-<versionCode> (Android <release>; SDK <sdk>; <abi>; <manufacturer> <model>; <lang>)`, например `AnixartApp/10.5-26101718 (Android 15; SDK 35; arm64-v8a; Google Pixel 8; ru)` |
| `Sign` | Аттестационный токен приложения (`Police`): MD5 сертификата подписи APK + пакет + SDK + время + случайные значения, перемешанные и закодированные Base64 |
| `X-Media-Session` | Отпечаток медиакодеков устройства (JNI-библиотека `media_codec`) |
| `X-Codec-Profile` | Строка вида `<a>.<b>.<c>[.<codec>[.<seal>]]`, производная от состояния UI, времени и медиакодеков |

Дополнительно:

- `API-Version: v2` — ровно на 3 эндпоинтах: `RelatedApi.related`, `SearchApi.releaseSearch`, `ProfilePreferenceApi.changeEmail`.
- `X-Long-Code: 1` — на части auth-эндпоинтов (`auth/resend`, `auth/restore`, `auth/restore/resend`, `auth/signUp` и регистрация через провайдеров).
- `Content-Type`: `application/json; charset=UTF-8` (Jackson) либо `application/x-www-form-urlencoded` / `multipart/form-data`.
- **Нет** `Authorization`, `Accept-Language`, cookie для API; gzip добавляет OkHttp.
- В плеере (ExoPlayer) к медиа-запросам добавляются `User-Agent` браузера, `Referer` и `Cookie` источника.

**Риск для Rust-клиента:** `Sign`, `X-Media-Session`, `X-Codec-Profile` генерируются из Android-платформы и нативных библиотек. Нужно проверить, обязательны ли они для сервера; возможно, сервер их лишь логирует. Это открытый вопрос (см. §12).

### 4.3 Передача токена

- Токен передаётся **только query-параметром** `token` (`@Query("token")`, 271 вхождение в API-интерфейсах), никогда не заголовком и не cookie.
- Хранится в настройках (`TOKEN`), передаётся каждым repository-вызовом.
- Публичные эндпоинты просто не передают параметр.

### 4.4 Конверт ответа и ошибки

```java
class Response { int code; }          // @JsonIgnoreProperties(ignoreUnknown = true)
class PageableResponse<T> extends Response {
    List<T> content;
    long totalCount;                 // total_count
    int totalPageCount;              // total_page_count
    int currentPage;                 // current_page
}
```

Коды `Response.code`:

| Код | Значение |
|---|---|
| 0 | успех |
| 1 | общая ошибка |
| 402 | бан (нельзя создавать/удалять контент) |
| 403 | постоянный бан (`PERM_BANNED`) |
| 2–10 | контекстные ошибки конкретных эндпоинтов (неверный логин/пароль/код, лимиты, занятый логин/email и т.д.) |

HTTP-ошибки (не 2xx) Retrofit отдаёт как `HttpException`; большинство экранов проверяют именно JSON-поле `code` при HTTP 200. Глобального конверта ошибок с сообщением нет.

### 4.5 Настройки HTTP-клиента

| Клиент | Таймауты | Особенности |
|---|---|---|
| Основной API | connect/read/write 10 с, callTimeout 0 | HTTP/2 + HTTP/1.1, редиректы, без кеша/пиннинга/логов |
| Загрузка URL-конфига | callTimeout 5 с | отдельный клиент |
| Медиа (плеер) | connect 15 с, read 30 с, write 20 с | DoH-фолбэк (Google/Cloudflare) при `PLAYER_DNS_FALLBACK_ENABLED`, UA/Referer/Cookie |
| Загрузка обновления APK | 15/30/15 с | — |

TLS: системные CA + встроенный ISRG Root, **без certificate pinning**.

### 4.6 Сериализация

- Конвертер: **Jackson** (Kotlin-модуль), без Gson/Moshi.
- Соглашение — snake_case: 169 `@JsonProperty`; `@JsonIgnoreProperties` на `Response`, `AchievementPreview`, `ProfileToken`; `@JsonRawValue` у payload статей и предложений.
- API-поверхность: 171 `@GET`, 129 `@POST`; 24 `@FormUrlEncoded`, 4 `@Multipart`, 8 `@Headers`.
- Для Rust: `serde` + `serde_json`, поля snake_case как есть, неизвестные поля игнорировать (`#[serde(default)]` / `deny_unknown_fields` не использовать).

---

## 5. Авторизация

Источник: `/tmp/opencode/notes/auth.md`, проверено по `network/api/AuthApi.java`, `network/response/auth/*`, `database/entity/profile/ProfileToken.java`, `repository/AuthRepository.java`.

### 5.1 Общая модель

- Все auth-запросы — `POST` на тот же Retrofit-инстанс и base URL, тело `application/x-www-form-urlencoded`, **без** параметра `token` (эндпоинты неаутентифицированные).
- В `AuthApi` 17 методов: 12 из них используют общие пути для входа и регистрации; сервер различает их по наличию полей `login`/`email`.
- Заголовок `X-Long-Code: 1` просит сервер выдать 5-значный код (иначе 4-значный).
- **Нет** `auth/logout`, `auth/refresh`, `auth/confirm`: подтверждение — это `auth/verify`, выход выполняется локально.
- `auth/firebase?token=<profile token>` вызывается при старте и возвращает `topicName` для FCM (в 10.5 не используется).

### 5.2 Эндпоинты

| Метод | Путь | Кодирование/заголовки | Параметры (имена в wire) | Ответ |
|---|---|---|---|---|
| `checkLogin` | `auth/checkLogin` | form | `login` | `CheckLoginResponse` |
| `firebase` | `auth/firebase` | query | `token` | `FirebaseResponse` |
| `resend` | `auth/resend` | form + `X-Long-Code` | `login, email, password, vkAccessToken, googleIdToken, telegramIdToken, yandexAccessToken, hash` | `ResendResponse` |
| `restore` | `auth/restore` | form + `X-Long-Code` | `data` | `RestoreResponse` |
| `restoreResend` | `auth/restore/resend` | form + `X-Long-Code` | `data, password, hash` | `RestoreResendResponse` |
| `restoreVerify` | `auth/restore/verify` | form | `data, password, hash, code` | `RestoreVerifyResponse` |
| `signIn` | `auth/signIn` | form | `login, password` | `SignInResponse` |
| `signInWithGoogle` | `auth/google` | form | `googleIdToken` | `GoogleResponse` |
| `signInWithTelegram` | `auth/telegram` | form | `telegramIdToken` | `TelegramResponse` |
| `signInWithVk` | `auth/vk` | form | `vkAccessToken` | `VkResponse` |
| `signInWithYandex` | `auth/yandex` | form | `yandexAccessToken` | `YandexResponse` |
| `signUp` | `auth/signUp` | form + `X-Long-Code` | `login, email, password` | `SignUpResponse` |
| `signUpWithGoogle` | `auth/google` | form + `X-Long-Code` | `login, email, googleIdToken` | `GoogleResponse` |
| `signUpWithTelegram` | `auth/telegram` | form + `X-Long-Code` | `login, email, telegramIdToken` | `TelegramResponse` |
| `signUpWithVk` | `auth/vk` | form + `X-Long-Code` | `login, email, vkAccessToken` | `VkResponse` |
| `signUpWithYandex` | `auth/yandex` | form + `X-Long-Code` | `login, email, yandexAccessToken` | `YandexResponse` |
| `verify` | `auth/verify` | form | `login, email, password, vkAccessToken, googleIdToken, telegramIdToken, yandexAccessToken, hash, code` | `VerifyResponse` |

Привязка/отвязка соцсетей и смена учётных данных (`ProfilePreferenceApi`, все с `?token=`):

| Метод | Путь | Параметры |
|---|---|---|
| `googleBind` / `googleUnbind` | `profile/preference/google/{bind,unbind}` | form `idToken` / — |
| `telegramBind` / `telegramUnbind` | `profile/preference/telegram/{bind,unbind}` | form `idToken` / — |
| `vkBind` / `vkUnbind` | `profile/preference/vk/{bind,unbind}` | form `accessToken` / — |
| `yandexBind` / `yandexUnbind` | `profile/preference/yandex/{bind,unbind}` | form `accessToken` / — |
| `changePassword` | `profile/preference/password/change` | form `current, new` |
| `changeEmail` | `profile/preference/email/change` | form `current_email, current_password, new_email` + `API-Version` |
| `changeEmailResend` | `profile/preference/email/resend` | form `new_email, current_email, current_password, hash` |
| `changeEmailVerify` | `profile/preference/email/verify` | query `new_email, code, hash` |
| `changeLogin` | `profile/preference/login/change` | query `login` |
| `changeLoginInfo` | `profile/preference/login/info` | — |
| `deleteLoginHistory` | `profile/preference/login/history/delete` | — |

### 5.3 Хранение сессии

- `ProfileToken{ long id; String token; }` — `token` и есть учётный пропуск, передаваемый как `?token=`.
- SharedPreferences `com.swiftsoft.anixartd.prefs`: `TOKEN`, `ID`, `PRIVILEGE_LEVEL_ID`, `RATING_SCORE`, `IS_GUEST`, `SPONSORSHIP_EXPIRES`.
- После успешного входа `AuthRepository` сохраняет `profile.id`, `privilegeLevel`, `ratingScore`, `profileToken.token`, `IS_GUEST=false` и строку `User` в Room.
- Решение на старте: если `TOKEN` пуст и `IS_GUEST=false` → `AuthActivity`, иначе → `MainActivity`. **Серверной проверки токена на старте нет.**
- **Нет refresh-токена и нет 401-интерсептора**: токен долгоживущий, ошибки приходят в JSON-поле `code` (0/1/402/403). Только `ProfileBadgeClaimPresenter` отдельно трактует HTTP 401/403.
- Выход (`MainPresenter`, событие из настроек): `FirebaseAuth.signOut()`, удаление FCM-токена, очистка ключей `ID, TOKEN, HASH, IS_GUEST, IS_SPONSOR, SPONSORSHIP_EXPIRES, IS_ADULT, CHANNEL_ID, RECENT_BADGES`, SharedPreferences `app_feature_config` и таблиц Room `User`, `Episode`, `LastWatchedEpisode` → `AuthActivity`.

### 5.4 Сценарии

- **Вход по email/паролю:** `SignInEmailFragment` проверяет логин и длину пароля 6..32 → `auth/signIn`; коды `2` = неверный логин, `3` = неверный пароль; при успехе сохраняются `profile`/`profileToken` → Main.
- **Гостевой режим:** `ID=0, PRIVILEGE_LEVEL_ID=1, RATING_SCORE=0, TOKEN="", IS_GUEST=true` → Main.
- **Регистрация:** `auth/signUp` (или соц-вариант) → `hash`, `code_length`, `code_time_left`, `codeTimestampExpires`, `suggested_logins` → экран `VerifyFragment` → `auth/verify(...)` → `profile`/`profileToken`. Повторная отправка — `auth/resend` (запрещена, пока код актуален).
- **Проверка логина:** `auth/checkLogin` (дебаунс, 3..20 символов) → `available` + `suggested_logins`.
- **Восстановление пароля:** `auth/restore(data)` → `hash` → `auth/restore/verify(data, password, hash, code)` → сохраняется как обычный вход; повтор — `auth/restore/resend`.
- **Соцвход:** ответ с `code=3` (`NOT_REGISTERED`) ведёт на регистрацию с сохранённым токеном провайдера; `code=2` — «invalid request».
- **Привязка соцсети:** если пользователь уже авторизован, полученный id/access token уходит в `ProfilePreferenceApi.*Bind`.

### 5.5 Модели и коды ошибок

- Общий конверт: `Response.code` (0 успех, 1 ошибка, 402 бан, 403 перманентный бан).
- Все ответы с кодом наследуют `CodeInputResponse`: `code_length`, `code_time_left` (секунды), `DEFAULT_CODE_LENGTH=4`, `MAX_CODE_LENGTH=5`.
- `SignInResponse`: `profile`, `profileToken`; коды `INVALID_LOGIN=2`, `INVALID_PASSWORD=3`.
- `SignUpResponse`: `hash`, `code_length`, `code_time_left`, `codeTimestampExpires`, `suggested_logins`; коды 2–10 (занятый логин/email, код уже отправлен/не отправлен, недоступен email-сервис, слишком много регистраций).
- `VerifyResponse`: `profile`, `profileToken`, `suggested_logins`; коды 2–11 (неверный/просроченный код, неверный hash, лимиты).
- `RestoreResponse`/`RestoreResendResponse`: `hash`, метаданные кода; `RestoreVerifyResponse`: `attempts_left`, `profile`, `profileToken`.
- Ответы провайдеров (`Google/Telegram/Vk/YandexResponse`): `hash`, метаданные кода, `profile`, `profileToken`, `suggested_logins` (у Yandex ещё `email`).
- `CheckLoginResponse`: `available`, `suggested_logins`.
- **Важно:** Jackson без naming strategy, поэтому на проводе ключи равны именам свойств: `profileToken` — camelCase, а `suggested_logins`, `code_length`, `code_time_left`, `attempts_left` — snake_case через `@JsonProperty`.

### 5.6 Telegram OAuth (PKCE, WebView)

- `client_id = 8789559054`, redirect `https://app1593901251-login.tg.dev/tglogin`, scope `openid profile`.
- `code_verifier` = Base64(SecureRandom(32 байта), NO_WRAP), хранится в SharedPreferences `telegram_auth`; `code_challenge = Base64(SHA-256(verifier))`, метод `S256`.
- Сначала `GET oauth.telegram.org/crossapp?...` (JSON, попытка передать вход в приложение Telegram), иначе WebView на `oauth.telegram.org/auth?...`; по достижении redirect-хоста управление возвращается в `AuthActivity`.
- Обмен кода: `POST https://oauth.telegram.org/token` (form: `grant_type=authorization_code, client_id, code, redirect_uri, code_verifier`) → `id_token`.
- Далее `auth/telegram` с `telegramIdToken` (вход/регистрация) либо привязка через `telegramBind`.

### 5.7 OAuth-провайдеры (публичные идентификаторы)

| Провайдер | Client id | Redirect |
|---|---|---|
| Google/Firebase | web client `983926366374-c3jvolf9t8e151mbgriuqi7uqnbt4c4p.apps.googleusercontent.com`; Firebase project `anime-ad-eb8b3` | FirebaseAuth/GoogleSignIn |
| VK ID | `54701760` | `vk54701760://vk.ru`, scope `email` |
| Yandex | `a980f00536554180b4826f7daa76f060` | `yxa980f00536554180b4826f7daa76f060://auth/finish` |
| Telegram | `8789559054` | `https://app1593901251-login.tg.dev/tglogin` |

(Секрет VK-клиента присутствует в манифесте APK и здесь не приводится.)

### 5.8 Что это значит для Rust-клиента

- Вход по email/паролю, регистрация, верификация и восстановление **полностью переносимы**: form-urlencoded, `reqwest` + `serde`.
- Нужно аккуратно поддерживать смешанный стиль ключей (camelCase `profileToken` и snake_case `code_length` и т.п.).
- `X-Long-Code: 1` важен для 5-значных кодов.
- Социальный вход: Telegram PKCE можно повторить через браузер + loopback/схему; Google/VK/Yandex зависят от разрешённых redirect-URI и наличия SDK-токенов. Для MVP достаточно email/пароля и гостевого режима.
- Капчи в приложении нет.
- Токен хранить в secret storage (keyring), а не в обычном конфиге.

---

## 6. API-инвентарь

Извлечено **42 Retrofit-интерфейса и 300 эндпоинтов**. Полный список с путями и параметрами — в Приложении A.

| Домен | API-интерфейсы | Эндпоинтов |
|---|---|---|
| Авторизация и аккаунт | AuthApi, ProfileApi, ProfilePreferenceApi, ProfileHealthApi, ProfileDeletionApi, ProfileBlockListApi, ProfileRoleListApi, ProfileBadgeApi, ProfileListApi | 74 |
| Каналы и статьи | ChannelApi, ArticleApi, ArticleSuggestionApi, AchievementApi | 45 |
| Лента и уведомления | FeedApi, NotificationApi, NotificationPreferenceApi | 38 |
| Каталог и поиск | ReleaseApi, RelatedApi, TypeApi, ScheduleApi, SearchApi, FilterApi, DiscoverApi, ConfigApi | 37 |
| Комментарии и голоса | ReleaseCommentApi, CollectionCommentApi, ArticleCommentApi, ProfileReleaseVoteApi | 34 |
| Эпизоды и видео | EpisodeApi, ReleaseVideoApi, ReleaseVideoAppealApi, ReleaseVideoFavoriteApi, ReleaseStreamingPlatformApi | 22 |
| Жалобы и модерация | ReportApi | 18 |
| Коллекции | CollectionApi, CollectionMyApi, CollectionFavoriteApi | 14 |
| Закладки и история | FavoriteApi, HistoryApi, ImportApi, ExportApi | 9 |
| Друзья и соц. функции | ProfileFriendApi | 9 |
| **Итого** | **42** | **300** |

Соглашения:

- Пути относительны базового URL: `release/{r_id}`, `auth/signIn`, `profile/my`.
- Идентификаторы — `long`; пагинация — `/{page}` + `PageableResponse<T>`.
- Параметр `token` присутствует почти везде (кроме публичных и части auth-эндпоинтов).
- Тело запроса — JSON-DTO (иногда form-urlencoded или multipart для загрузки медиа).

---

## 7. Модели данных

Полный инвентарь полей (233 класса) — в Приложении B. Здесь описаны опорные сущности.

### 7.1 Базовые конверты

- `Response` / `PageableResponse<T>` — см. §4.4.
- DTO лежат в `network/request/**` (41 класс) и `network/response/**` (111 классов); сущности домена — в `database/entity/**` (81 класс).

### 7.2 Ключевые сущности

- **Release** (`database/entity/release/Release`): id, названия (RU/original/alt), изображения, тип, статус, годы, жанры, рейтинг/голоса, счётчики, описание, связанные поля. Используется везде как элемент каталога и списков.
- **Profile** (`database/entity/profile/Profile`): id, логин, аватар/обложка, статус, уровень привилегий, бейджи, статистика, privacy-настройки, `FriendStatus` (PENDING_FIRST_SECOND, PENDING_SECOND_FIRST, FRIEND), соц. ссылки, время просмотра.
- **Episode** (`database/entity/episode/Episode`): id, release, source, releaseId, sourceId, name, url, quality, iframe, isFiller, isWatched, position, playbackPosition, addedDate.
- **Type / Source**: вариант перевода/озвучки (`name`, `workers`, `isSub`, качество, число эпизодов, просмотры, pinned) и конкретный хостинг внутри него.
- **Collection**: пользовательская подборка релизов с обложкой, автором, комментариями и избранным.
- **Comment** (release/collection/article): общий каркас с вложенными ответами, голосами, спойлерами и популярным комментарием.
- **Article / Channel**: статья хранит `ArticlePayload` (версия `2.26.5`) с блоками `paragraph|header|quote|list|media|embed|delimiter|unsupported`; канал — «блог»-издатель с подпиской, модерацией и правами.
- **Notification**: полиморфные по JSON-полю `type` (`friend`, `episode`, `releaseComment`, `collectionComment`, `myCollection`, `article`, `articleComment`, `myArticle`, `relatedRelease`), базовые поля `id`, `is_new`, `is_pushed`, `timestamp`.
- **Preference-модели**: настройки уведомлений, приватности, профиля, статусов.

### 7.3 Перечисления и коды

- Коды ответа сервера: см. §4.4.
- `FriendStatus`, `AppealStatus/AppealType/EntityType` (enforcement), `ProfileStatusNotificationPreference.Status` (FAVORITE_STATUS, STATUS_WATCHING, STATUS_PLAN, STATUS_COMPLETED, STATUS_HOLD_ON, STATUS_DROPPED) и др. Полный список внутренних enum ограничен обфускацией; значения, встречающиеся в API, перечислены в Приложении C.

---

## 8. Пользовательские функции (карта экранов)

Источник: `/tmp/opencode/notes/features.md`.

### 8.1 Корневая навигация

Пять вкладок (bottom bar и TV navigation rail): **Home, Discover, Bookmarks, Feed, Profile** + `NeedAuthFragment` для гостя.

### 8.2 Экраны по областям

| Область | Основные экраны и функции |
|---|---|
| Home | 9 внутренних вкладок: пользовательский фильтр, Аниме (Япония), Донхуа (Китай), Актуальное, Онгоинги, Анонсы, Завершённые, Фильмы, OVA; сетка релизов с сортировкой/фильтром/переключением вида |
| Discover | хаб: топ, расписание, коллекции, фильтр, случайный релиз, «сейчас смотрят», рекомендации, секционные подборки |
| Bookmarks | 8 вкладок: коллекции, история, избранное и 6 списков статусов; поиск, сортировка, фильтр, удаление; импорт/экспорт |
| Feed | Моя лента / Последнее / Свои каналы; поиск по ленте; создание статьи/канала |
| Profile | профиль (свой/чужой), соц. страницы, комментарии, друзья и заявки, списки, бейджи, истории входа, health/enforcement, роли, видео и апелляции, избранные/неоценённые релизы, заблокированные |
| Release | страница релиза: шапка, описание, скриншоты, видео, связанные, коллекции, бейджи, популярные комментарии, платформы, голосование; действия — оценка, список, избранное, просмотр, поделиться, ярлык, жалоба, уведомления по эпизодам |
| Episodes/Player | список озвучек/источников/эпизодов, отметки просмотра, скачивание, выбор качества и плеера, встроенный/веб/внешний плеер, плейлисты, торрент-поиск Torlook |
| Collection | страница коллекции, список, коллекции профиля, редактор, комментарии/ответы/голоса |
| Channels | все каналы/рекомендации, страница канала, свои каналы, редактор, блокировки/муты/права |
| Articles | чтение, редактор (WebView), предпросмотр, предложения, голоса, репосты, комментарии |
| Search | 7 типов поиска: релизы, профили, каналы, подписчики канала, коллекции, статьи, лента (+ избранное/история/списки профиля в SearchApi) |
| Notifications | инбокс с фильтрами, пагинацией, «прочитать все», удалением и переходом к контенту |
| Auth | вход, регистрация, восстановление, верификация, OAuth-фрагменты |
| Settings | main, notifications, playback, appearance, data, ads, additional, profile, per-release notifications, смена логина, удаление аккаунта |
| Прочее | фильтр и результаты фильтра, жалобы, расписание, диалоги/шиты, WebView-экраны |

### 8.3 Основные потоки

1. Запуск → диплинк/проверка токена → Auth или Main.
2. Вход (email или VK/Telegram/Google/Yandex) → верификация → Main.
3. Каталог/поиск → релиз → эпизоды → плеер → сохранение прогресса.
4. Закладки/списки профиля → релиз; импорт/экспорт.
5. Социальные функции: лента, каналы, статьи, комментарии, друзья, бейджи.
6. Профиль → настройки → предпочтения.

### 8.4 Настройки (важно для GUI)

Ключи `Prefs` (SharedPreferences `com.swiftsoft.anixartd.prefs`): `TOKEN`, `IS_GUEST`, `ID`, `PRIVILEGE_LEVEL_ID`, `BASE_URL`, `STATIC_DOMAIN`, `SHOULD_USE_MIRROR_URLS`, `AUTO_PLAY`, `SELECTED_PLAYER`, `SELECTED_THIRD_PARTY_PLAYER`, `SELECTED_PLAYER_SPEED`, `PLAYER_REWIND_TIME` (по умолчанию 85), `PLAYER_DNS_FALLBACK_ENABLED`, `VIEW_TYPE`, `HOME_DEFAULT_PAGE`, `HOME_CUSTOM_FILTER_TAB_NAME`, `EPISODE_WIDGETS_HIDDEN`, `SNOWFALL`, `SEARCH_BAR_ICON_*`, `AD_BANNER_BLOCK_ID`, `CHANNEL_ID`, и др. Отдельно: `API_BASE_URL`, `EDITOR_URL`, `IFRAME_EMBED_URL`, `KODIK_AD_IFRAME_URL`, `APP_ICON`.

Глобальные настройки из preference XML: тема (`night_mode`: light/dark/system/power-save), уведомления, воспроизведение (плеер, качество, перемотка, автоплей, DoH), внешний вид (иконка, списки/карточки, компактный низ), данные (импорт/экспорт, кеш изображений), реклама, дополнительные (экономия трафика, альтернативное соединение, очистка WebView), профиль/аккаунт (разлогин, аватар/обложка, статус, логин, бейдж, соц. страницы, приватность, блок-лист, health, email/пароль, привязки сервисов, удаление).

### 8.5 Android-манифест (что переносить)

- Разрешения: INTERNET, ACCESS_NETWORK_STATE, POST_NOTIFICATIONS, WAKE_LOCK, VIBRATE, доступ к медиа и файлам, установка APK (только Android).
- Диплинки: `anixart://` и https-хосты `anixart-app.com`, `anixartapp.com`, `anixart.app`, `anixart.tv` (+ `mirror.` и `beta.`) с путями `/release|collection|profile|channel|article|filter|achievement`; OAuth-редиректы Telegram/VK/Yandex/Firebase.
- Сервисы: FCM/AppMetrica push, SilentPushReceiver, Yandex Ads, Firebase/VK/Yandex Auth, FileProvider.
- Нет home-screen виджетов; «эпизодный виджет» — внутренний виджет канала.

### 8.6 Ядро и опциональность для Linux-клиента

**Обязательно:** вход/хранение токена/гостевой режим, 5 вкладок, страница релиза, эпизоды → плеер, поиск, закладки/списки/история, профиль/друзья/комментарии, уведомления, настройки (тема, воспроизведение, вид), диплинки.

**Важно, но вторично:** коллекции, каналы, статьи (чтение), фильтр/сохранённые фильтры, расписание, топы, рекомендации, бейджи, роли, health, блок-листы, история входов, импорт/экспорт, проверка обновлений.

**Опционально/мобильное:** PiP, TV-рельс, смена иконки, ярлыки, OAuth-SDK, реклама, шейдеры Anime4K, системный DownloadManager, Torlook, встраиваемые Kodik/iframe-плееры, установка AnixPlayer APK.

---

## 9. Воспроизведение видео

Источник: `/tmp/opencode/notes/player.md`.

### 9.1 Цепочка воспроизведения

1. `GET episode/target/{releaseId}/{sourceId}/{position}` обновляет URL эпизода (без токена).
2. Выбор парсера по хосту (`Parser.Companion`).
3. Парсер делает собственные HTTP-запросы и регулярками/JSON извлекает карту `качество → URL` (+ Cookie/Referer).
4. Плееру передаётся `ParsedEpisode{qualities, title, cookie, referer}`.
5. Прогресс: `episode/watch|unwatch`, `history/add|{page}|delete` + локальные таблицы Room `Episode`, `LastWatchedEpisode`.

### 9.2 Парсеры (11 семейств хостов)

| Хосты | Источник | Результат |
|---|---|---|
| kodik.cc/info, aniqit.com, kodikplayer.com | Kodik API `kodikres.com/api/video-links` | HLS-манифест + MP4 |
| video.sibnet.ru | страница → HEAD/редиректы | MP4 |
| sovetromantica.com | страница → m3u8 | HLS 360–1080 |
| my.mail.ru | `my.mail.ru/+/video/meta/<id>` + cookie | MP4 |
| myvi.top | страница → `CreatePlayer(...)` | прямой URL |
| secvideo1.online, csst.online, sstrge.online | страница → `file:"..."` | MP4 360–1080 |
| anilibria.tv, new.anilib.one, anixart.libria.fun, anilibria.top | `anilibria.top/api/v1/anime/releases/<id>` | HLS 480–1080 |
| studiomir.club | `api.studiomir.club/api?ani=...` | HLS 720–2160 |
| vkvideo.ru, vk.com | анонимный токен VK → `video.get` | MP4 144–2160 |
| rutube.ru | `rutube.ru/api/play/options/...` → m3u8 | HLS |
| ok.ru | страница → `data-options` | MP4 по имени качества |

YouTube/VK-embed и произвольные iframe открываются в WebView (`EmbedActivity`, `WebPlayerActivity`). Kodik перед показом может открыть рекламный iframe (`KodikAdActivity`) — для Rust-клиента эту рекламу можно пропустить, поток от неё не зависит.

### 9.3 Плеер

- Android: Media3/ExoPlayer, HLS/DASH/MP4. Есть PiP, жесты (свайп-перемотка, двойной тап ±10 с, удержание 2x), скорость 0.25–3x, режимы вписывания, запоминание позиции, DoH-фолбэк, GLSL-шейдер «Anime4K».
- Нет субтитров, выбора дорожек и Chromecast.
- Веб-плеер: WebView с adblock-списком, Referer, блокировкой ориентации; embed-плеер: YouTube IFrame API и VK iframe.

**Требование к Rust-клиенту:** встраиваемый mpv (libmpv через `--wid`/render API) или GStreamer. Парсеры переносимы на `reqwest`/`serde`/`regex` с передачей Referer/Cookie/UA. Для YouTube/VK-embed и произвольных iframe нужен WebView (или `yt-dlp`).

---

## 10. Интеграции: уведомления, диплинки, импорт/экспорт, статьи

Источник: `/tmp/opencode/notes/integrations.md`.

- **Push:** только FCM, обёрнутый AppMetrica Push; регистрация токена идёт в AppMetrica (эндпоинт `auth/firebase` возвращает неиспользуемый `topicName`). 11 типов payload-действий (`ACTION_OPEN_RELEASE`, `ACTION_OPEN_EPISODE`, `ACTION_OPEN_RELEASE_COMMENT`, … `ACTION_REPORT_PROCESS`) с параметрами. На Linux транспорта FCM нет → опрос `notification/*` или собственный канал.
- **Диплинки:** схема `anixart://` и https-хосты; типы `DEEP_LINK_TYPE_*`; фильтр принимает ~18 query-параметров. На Linux — парсер URL + регистрация схемы через xdg.
- **Импорт:** только Shikimori (JSON-массив `{target_id, status}`) → `POST import/bookmarks` (лимит — код 2). MyAnimeList отсутствует.
- **Экспорт:** `POST export/bookmarks?sort=` c телом `{bookmarks_export_profile_lists:[int]}` → релизы; CSV/TXT формируются на клиенте.
- **Статьи/каналы:** версионированный JSON-контент (`2.26.5`, 8 типов блоков), нативный рендеринг, полный REST CRUD/комментарии/голоса/подписки/модерация; редактор — WebView с JS-мостом и токеном загрузки медиа.
- **Обновления:** `config/toggles` (версии, ссылки, флаги), `config/anixplayer`; на Linux нужен свой механизм пакетирования/обновления.

---

## 11. Требования к Rust-клиенту и предлагаемая архитектура

> Это предложение (моё решение), а не факт из APK.

### 11.1 Технологический стек (предложение)

| Слой | Кандидаты | Рекомендация |
|---|---|---|
| GUI | `slint`, `egui`, `iced`, GTK4+libadwaita | **Slint** для десктопного нативного UI или **GTK4** для «родного» Linux-вида; `egui` — быстрее прототипировать |
| HTTP | `reqwest` (rustls) + `serde`/`serde_json` | да |
| Асинхронность | `tokio` | да |
| БД/кеш | `sqlx`/`rusqlite` (SQLite) | да |
| Секреты | `keyring` (Secret Service), `secrecy` | да |
| Видео | `libmpv` (mpv render API), альтернатива GStreamer | **libmpv** — HLS/MP4 из коробки |
| Изображения | `image`, дисковый кеш | да |
| Логи | `tracing` | да |
| Уведомления | `notify-rust` (D-Bus) | да |
| Диплинки | xdg desktop-entry + парсер URL | да |
| WebView (опционально) | `wry`/`webkit2gtk` | только для embed/редактора |

### 11.2 Модули

```
anixart-desktop/
  crates/
    api/        # HTTP-клиент, base-url resolver, DTO (serde), 42 интерфейса
    domain/     # сервисы: каталог, закладки, профиль, комментарии, уведомления, плеер
    store/      # SQLite-кеш, настройки, токен (keyring)
    ui/         # экраны, навигация, состояние
    player/     # libmpv + парсеры видеохостингов
    integrations/ # диплинки, импорт/экспорт, экспорт файлов
  app/          # сборка, конфиг, логирование
```

### 11.3 Этапы

1. **MVP:** API-клиент + модели, вход email/пароль (и гостевой режим), каталог/поиск, страница релиза, закладки/списки/история, профиль, базовый UI.
2. **Плеер:** эпизоды → парсеры → mpv, прогресс просмотра, история.
3. **Социальное:** комментарии/голоса, лента, уведомления (опрос), друзья, коллекции.
4. **Контент:** каналы, статьи (чтение), фильтр, расписание, топы, рекомендации, импорт/экспорт.
5. **Полировка:** диплинки, кеш изображений, темы, настройки, упаковка (AppImage/Flatpak/deb).

### 11.4 Риски

- Аттестационные заголовки (`Sign`, `X-Media-Session`, `X-Codec-Profile`) могут быть обязательны на сервере.
- OAuth-провайдеры (Google/VK/Yandex/Telegram) на десктопе зависят от разрешённых redirect-схем; надёжнее всего email/пароль и Telegram через loopback.
- Captcha при входе/регистрации (если есть) нужно решать отдельно.
- WebView-редактор статей и встраиваемые плееры не переносятся один в один.
- Неофициальный клиент: условия использования сервиса и риск блокировки аккаунта.

---

## 12. Открытые вопросы и пробелы

1. Обязательны ли заголовки `Sign` / `X-Media-Session` / `X-Codec-Profile` для API? Не проверено живыми запросами.
2. Точный health-check запрос при выборе base URL не декомпилировался.
3. Где именно сохраняется URL из silent-push (тело метода не декомпилировалось).
4. `FirebaseResponse.topicName` возвращается сервером, но не используется.
5. Часть строк обфусцирована LSParanoid; значения по умолчанию (editor URL, static domain) лежат в SharedPreferences, а не в APK.
6. Captcha и лимиты регистрации/входа требуют проверки на живом API.
7. Требуется юридическая проверка: клиент неофициальный.

---

## Приложение A. Полный инвентарь API (300 эндпоинтов)

Формат: `### <ApiInterface>` → аннотация HTTP-метода и сигнатура Java-метода (путь, параметры, тело, тип ответа).

### AchievementApi
- `@GET("achievement/get/{code}")`
  - `Observable<AchievementResponse> claimCode(@Path("code") String code, @Query("badge_id") long badgeId, @Query("token") String token);`
- `@GET("achievement/preview/{code}")`
  - `Observable<AchievementPreviewResponse> previewCode(@Path("code") String code);`

### ArticleApi
- `@GET("article/{a_id}")`
  - `Observable<ArticleResponse> article(@Path("a_id") long articleId, @Query("token") String token);`
- `@POST("article/create/{c_id}")`
  - `Observable<ArticleCreateEditResponse> create(@Path("c_id") long channelId, @Body ArticleCreateEditRequest articleCreateEditRequest, @Query("token") String token);`
- `@POST("article/delete/{a_id}")`
  - `Observable<ArticleDeleteResponse> delete(@Path("a_id") long articleId, @Query("token") String token);`
- `@POST("article/edit/{a_id}")`
  - `Observable<ArticleCreateEditResponse> edit(@Path("a_id") long articleId, @Body ArticleCreateEditRequest articleCreateEditRequest, @Query("token") String token);`
- `@GET("article/edit/pinned/{a_id}")`
  - `Observable<ArticleEditPinnedResponse> editIsPinned(@Path("a_id") long articleId, @Query("is_pinned") boolean isPinned, @Query("token") String token);`
- `@POST("article/event")`
  - `Observable<Response> hits(@Body ArticleEventRequest articleEventRequest, @Query("token") String token);`
- `@GET("article/mute/{a_id}")`
  - `Observable<ArticleMuteResponse> mute(@Path("a_id") long articleId, @Query("token") String token);`
- `@GET("article/reposts/{a_id}/{page}")`
  - `Observable<PageableResponse<Article>> reposts(@Path("a_id") long articleId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@GET("article/unmute/{a_id}")`
  - `Observable<ArticleMuteResponse> unmute(@Path("a_id") long articleId, @Query("token") String token);`
- `@GET("article/vote/{a_id}/{vote}")`
  - `Observable<Response> vote(@Path("a_id") long articleId, @Path("vote") int vote, @Query("token") String token);`
- `@POST("article/votes/{a_id}/{page}")`
  - `Observable<PageableResponse<Profile>> votes(@Path("a_id") long articleId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`

### ArticleCommentApi
- `@POST("article/comment/add/{articleId}")`
  - `Observable<CommentAddResponse<ArticleComment>> add(@Path("articleId") long articleId, @Body CommentAddRequest commentAddRequest, @Query("token") String token);`
- `@GET("article/comment/{articleId}")`
  - `Observable<ArticleComment> comment(@Path("articleId") long articleId, @Query("token") String token);`
- `@GET("article/comment/all/{a_id}/{page}")`
  - `Observable<PageableResponse<ArticleComment>> comments(@Path("a_id") long articleId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@GET("article/comment/all/{a_id}/popular")`
  - `Observable<PageableResponse<ArticleComment>> commentsPopular(@Path("a_id") long articleId, @Query("token") String token);`
- `@GET("article/comment/delete/{commentId}")`
  - `Observable<CommentDeleteResponse> delete(@Path("commentId") long commentId, @Query("token") String token);`
- `@POST("article/comment/edit/{commentId}")`
  - `Observable<CommentEditResponse> edit(@Path("commentId") long commentId, @Body CommentEditRequest commentEditRequest, @Query("token") String token);`
- `@POST("article/comment/process/{commentId}")`
  - `Observable<Response> process(@Path("commentId") long commentId, @Body CommentProcessRequest commentProcessRequest, @Query("token") String token);`
- `@GET("article/comment/all/profile/{p_id}/{page}")`
  - `Observable<PageableResponse<ArticleComment>> profileComments(@Path("p_id") long profileId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@POST("article/comment/replies/{commentId}/{page}")`
  - `Observable<PageableResponse<ArticleComment>> replies(@Path("commentId") long commentId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@GET("article/comment/vote/{commentId}/{vote}")`
  - `Observable<Response> vote(@Path("commentId") long commentId, @Path("vote") int vote, @Query("token") String token);`
- `@POST("article/comment/votes/{commentId}/{page}")`
  - `Observable<PageableResponse<Profile>> votes(@Path("commentId") long commentId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`

### ArticleSuggestionApi
- `@GET("article/suggestion/{a_id}")`
  - `Observable<ArticleResponse> articleSuggestion(@Path("a_id") long articleSuggestionId, @Query("token") String token);`
- `@POST("article/suggestion/all/{page}")`
  - `Observable<PageableResponse<Article>> articleSuggestions(@Path("page") int page, @Body ArticleSuggestionsFilterRequest articlesFilterRequest, @Query("token") String token);`
- `@POST("article/suggestion/create/{b_id}")`
  - `Observable<ArticleCreateEditResponse> create(@Path("b_id") long channelId, @Body ArticleSuggestionCreateEditRequest articleSuggestionCreateEditRequest, @Query("token") String token);`
- `@POST("article/suggestion/delete/{a_id}")`
  - `Observable<ArticleSuggestionDeleteResponse> delete(@Path("a_id") long articleSuggestionId, @Query("token") String token);`
- `@POST("article/suggestion/edit/{a_id}")`
  - `Observable<ArticleCreateEditResponse> edit(@Path("a_id") long articleSuggestionId, @Body ArticleSuggestionCreateEditRequest articleSuggestionCreateEditRequest, @Query("token") String token);`
- `@POST("article/suggestion/publish/{a_id}")`
  - `Observable<ArticleCreateEditResponse> publish(@Path("a_id") long articleSuggestionId, @Query("is_signed") boolean isSigned, @Query("token") String token);`

### AuthApi
- `@POST("auth/checkLogin")`
  - `Observable<CheckLoginResponse> checkLogin(@Field("login") String login);`
- `@POST("auth/firebase")`
  - `Observable<FirebaseResponse> firebase(@Query("token") String token);`
- `@POST("auth/resend")`
  - `Observable<ResendResponse> resend(@Field("login") String login, @Field("email") String email, @Field("password") String password, @Field("vkAccessToken") String vkAccessToken, @Field("googleIdToken") String googleIdToken, @Field("telegramIdToken") String telegramIdToken, @Field("yandexAccessToken") String yandexAccessToken, @Field("hash") String hash);`
- `@POST("auth/restore")`
  - `Observable<RestoreResponse> restore(@Field("data") String data);`
- `@POST("auth/restore/resend")`
  - `Observable<RestoreResendResponse> restoreResend(@Field("data") String data, @Field("password") String token, @Field("hash") String hash);`
- `@POST("auth/restore/verify")`
  - `Observable<RestoreVerifyResponse> restoreVerify(@Field("data") String data, @Field("password") String token, @Field("hash") String hash, @Field("code") String code);`
- `@POST("auth/signIn")`
  - `Observable<SignInResponse> signIn(@Field("login") String login, @Field("password") String token);`
- `@POST("auth/google")`
  - `Observable<GoogleResponse> signInWithGoogle(@Field("googleIdToken") String googleIdToken);`
- `@POST("auth/telegram")`
  - `Observable<TelegramResponse> signInWithTelegram(@Field("telegramIdToken") String telegramIdToken);`
- `@POST("auth/vk")`
  - `Observable<VkResponse> signInWithVk(@Field("vkAccessToken") String vkAccessToken);`
- `@POST("auth/yandex")`
  - `Observable<YandexResponse> signInWithYandex(@Field("yandexAccessToken") String yandexAccessToken);`
- `@POST("auth/signUp")`
  - `Observable<SignUpResponse> signUp(@Field("login") String login, @Field("email") String email, @Field("password") String token);`
- `@POST("auth/google")`
  - `Observable<GoogleResponse> signUpWithGoogle(@Field("login") String login, @Field("email") String email, @Field("googleIdToken") String googleIdToken);`
- `@POST("auth/telegram")`
  - `Observable<TelegramResponse> signUpWithTelegram(@Field("login") String login, @Field("email") String email, @Field("telegramIdToken") String telegramIdToken);`
- `@POST("auth/vk")`
  - `Observable<VkResponse> signUpWithVk(@Field("login") String login, @Field("email") String email, @Field("vkAccessToken") String vkAccessToken);`
- `@POST("auth/yandex")`
  - `Observable<YandexResponse> signUpWithYandex(@Field("login") String login, @Field("email") String email, @Field("yandexAccessToken") String yandexAccessToken);`
- `@POST("auth/verify")`
  - `Observable<VerifyResponse> verify(@Field("login") String login, @Field("email") String email, @Field("password") String password, @Field("vkAccessToken") String vkAccessToken, @Field("googleIdToken") String googleIdToken, @Field("telegramIdToken") String telegramIdToken, @Field("yandexAccessToken") String yandexAccessToken, @Field("hash") String hash, @Field("code") String code);`

### ChannelApi
- `@POST("channel/{c_id}/article/all/{page}")`
  - `Observable<PageableResponse<Article>> articles(@Path("c_id") long channelId, @Path("page") int page, @Query("token") String token);`
- `@POST("channel/avatar/upload/{c_id}") @Multipart`
  - `Observable<ChannelUploadCoverAvatarResponse> avatarUpload(@Path("c_id") long channelId, @Part MultipartBody.Part image, @Query("token") String token);`
- `@GET("channel/{c_id}/block/{p_id}")`
  - `Observable<ChannelBlockResponse> block(@Path("c_id") long channelId, @Path("p_id") long profileId, @Query("token") String token);`
- `@POST("channel/{c_id}/block/manage")`
  - `Observable<ChannelBlockResponse> blockManage(@Path("c_id") long channelId, @Body ChannelBlockManageRequest channelBlockManageRequest, @Query("token") String token);`
- `@GET("channel/{c_id}/block/all/{page}")`
  - `Observable<PageableResponse<ChannelProfile>> blocks(@Path("c_id") long channelId, @Path("page") int page, @Query("token") String token);`
- `@GET("channel/blog/{p_id}")`
  - `Observable<ChannelResponse> blog(@Path("p_id") long profileId, @Query("token") String token);`
- `@GET("channel/{c_id}")`
  - `Observable<ChannelResponse> channel(@Path("c_id") long channelId, @Query("token") String token);`
- `@POST("channel/all/{page}")`
  - `Observable<PageableResponse<Channel>> channels(@Path("page") int page, @Body ChannelsFilterRequest channelsFilterRequest, @Query("token") String token);`
- `@POST("channel/cover/delete/{c_id}")`
  - `Observable<ChannelUploadCoverAvatarResponse> coverDelete(@Path("c_id") long channelId, @Query("token") String token);`
- `@POST("channel/cover/upload/{c_id}") @Multipart`
  - `Observable<ChannelUploadCoverAvatarResponse> coverUpload(@Path("c_id") long channelId, @Part MultipartBody.Part image, @Query("token") String token);`
- `@POST("channel/create")`
  - `Observable<ChannelCreateEditResponse> create(@Body ChannelCreateEditRequest channelCreateEditRequest, @Query("token") String token);`
- `@POST("channel/blog/create")`
  - `Observable<BlogCreateResponse> createBlog(@Query("token") String token);`
- `@POST("channel/delete/{c_id}")`
  - `Observable<ChannelDeleteResponse> delete(@Path("c_id") long channelId, @Query("token") String token);`
- `@POST("channel/edit/{c_id}")`
  - `Observable<ChannelCreateEditResponse> edit(@Path("c_id") long channelId, @Body ChannelCreateEditRequest channelCreateEditRequest, @Query("token") String token);`
- `@GET("channel/{c_id}/editor/available")`
  - `Observable<EditorAvailableResponse> editorAvailable(@Path("c_id") long channelId, @Query("is_suggestion") boolean isSuggestion, @Query("is_edit_mode") boolean isEditMode, @Query("token") String token);`
- `@GET("channel/editor/available/all")`
  - `Observable<EditorChannelsResponse> editorAvailableChannels(@Query("token") String token, @Query("only_subscribed") Boolean onlySubscribed);`
- `@POST("channel/mute/{c_id}")`
  - `Observable<ArticleMuteResponse> mute(@Path("c_id") long channelId, @Query("token") String token);`
- `@GET("channel/mute/all/{page}")`
  - `Observable<PageableResponse<Channel>> mutes(@Path("page") int page, @Query("token") String token);`
- `@POST("channel/{c_id}/permission/manage")`
  - `Observable<ChannelPermissionManageResponse> permissionManage(@Path("c_id") long channelId, @Body ChannelPermissionManageRequest channelPermissionManageRequest, @Query("token") String token);`
- `@POST("channel/{c_id}/permission/all/{page}")`
  - `Observable<PageableResponse<ChannelProfile>> permissions(@Path("c_id") long channelId, @Path("page") int page, @Body ChannelPermissionsFilterRequest channelPermissionsFilterRequest, @Query("token") String token);`
- `@GET("channel/recommendations/{page}")`
  - `Observable<PageableResponse<Channel>> recommendations(@Path("page") int page, @Query("token") String token, @Query("is_blog") Boolean isBlog, @Query("exclude_subscribed") Boolean excludeSubscribed);`
- `@POST("channel/subscribe/{c_id}")`
  - `Observable<ChannelSubscribeResponse> subscribe(@Path("c_id") long channelId, @Query("token") String token);`
- `@GET("channel/subscription/count")`
  - `Observable<SubscriptionCountResponse> subscriptionCount(@Query("token") String token);`
- `@GET("channel/subscription/all/{page}")`
  - `Observable<PageableResponse<Channel>> subscriptions(@Path("page") int page, @Query("token") String token, @Query("sort") int sort);`
- `@POST("channel/unmute/{c_id}")`
  - `Observable<ArticleMuteResponse> unmute(@Path("c_id") long channelId, @Query("token") String token);`
- `@POST("channel/unsubscribe/{c_id}")`
  - `Observable<ChannelUnsubscribeResponse> unsubscribe(@Path("c_id") long channelId, @Query("token") String token);`

### CollectionApi
- `@GET("collection/{id}")`
  - `Observable<CollectionResponse> collection(@Path("id") long collectionId, @Query("token") String token);`
- `@GET("collection/all/{page}")`
  - `Observable<PageableResponse<Collection>> collections(@Path("page") int page, @Query("previous_page") int previousPage, @Query("where") int where, @Query("sort") int sort, @Query("token") String token);`
- `@GET("collection/all/profile/{p_id}/{page}")`
  - `Observable<PageableResponse<Collection>> profileCollections(@Path("p_id") long profileId, @Path("page") int page, @Query("token") String token);`
- `@GET("collection/all/release/{r_id}/{page}")`
  - `Observable<PageableResponse<Collection>> releaseCollections(@Path("r_id") long releaseId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@GET("collection/{id}/releases/{page}")`
  - `Observable<PageableResponse<Release>> releases(@Path("id") long collectionId, @Path("page") int page, @Query("token") String token);`

### CollectionCommentApi
- `@POST("collection/comment/add/{collectionId}")`
  - `Observable<CommentAddResponse<CollectionComment>> add(@Path("collectionId") long collectionId, @Body CommentAddRequest collectionCommentAddRequest, @Query("token") String token);`
- `@GET("collection/comment/{collectionId}")`
  - `Observable<CollectionComment> comment(@Path("collectionId") long collectionId, @Query("token") String token);`
- `@GET("collection/comment/all/{collectionId}/{page}")`
  - `Observable<PageableResponse<CollectionComment>> comments(@Path("collectionId") long collectionId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@GET("collection/comment/delete/{commentId}")`
  - `Observable<CommentDeleteResponse> delete(@Path("commentId") long commentId, @Query("token") String token);`
- `@POST("collection/comment/edit/{commentId}")`
  - `Observable<CommentEditResponse> edit(@Path("commentId") long commentId, @Body CommentEditRequest commentEditRequest, @Query("token") String token);`
- `@POST("collection/comment/process/{commentId}")`
  - `Observable<Response> process(@Path("commentId") long commentId, @Body CommentProcessRequest commentProcessRequest, @Query("token") String token);`
- `@GET("collection/comment/all/profile/{p_id}/{page}")`
  - `Observable<PageableResponse<CollectionComment>> profileComments(@Path("p_id") long profileId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@POST("collection/comment/replies/{commentId}/{page}")`
  - `Observable<PageableResponse<CollectionComment>> replies(@Path("commentId") long commentId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@GET("collection/comment/vote/{commentId}/{vote}")`
  - `Observable<Response> vote(@Path("commentId") long commentId, @Path("vote") int vote, @Query("token") String token);`
- `@GET("collection/comment/votes/{commentId}/{page}")`
  - `Observable<PageableResponse<Profile>> votes(@Path("commentId") long commentId, @Path("page") int page, @Query("sort") Integer sort, @Query("token") String token);`

### CollectionFavoriteApi
- `@GET("collectionFavorite/add/{id}")`
  - `Observable<FavoriteCollectionAddResponse> add(@Path("id") long collectionId, @Query("token") String token);`
- `@GET("collectionFavorite/delete/{id}")`
  - `Observable<FavoriteCollectionDeleteResponse> delete(@Path("id") long collectionId, @Query("token") String token);`
- `@GET("collectionFavorite/all/{page}")`
  - `Observable<PageableResponse<Collection>> favorites(@Path("page") int page, @Query("token") String token);`

### CollectionMyApi
- `@POST("collectionMy/create")`
  - `Observable<CollectionCreateEditResponse> create(@Body CollectionCreateEditRequest collectionCreateEditRequest, @Query("token") String token);`
- `@GET("collectionMy/delete/{collectionId}")`
  - `Observable<CollectionDeleteResponse> delete(@Path("collectionId") long collectionId, @Query("token") String token);`
- `@POST("collectionMy/edit/{collectionId}")`
  - `Observable<CollectionCreateEditResponse> edit(@Path("collectionId") long collectionId, @Body CollectionCreateEditRequest collectionCreateEditRequest, @Query("token") String token);`
- `@POST("collectionMy/editImage/{collectionId}") @Multipart`
  - `Observable<CollectionEditImageResponse> editImage(@Path("collectionId") long collectionId, @Part MultipartBody.Part image, @Part("name") RequestBody name, @Query("token") String token);`
- `@GET("collectionMy/release/add/{collectionId}")`
  - `Observable<ReleaseAddCollectionResponse> releaseAdd(@Path("collectionId") long collectionId, @Query("release_id") long releaseId, @Query("token") String token);`
- `@GET("collectionMy/{id}/releases")`
  - `Observable<PageableResponse<Release>> releases(@Path("id") long collectionId, @Query("token") String token);`

### ConfigApi
- `@GET("config/anixplayer")`
  - `Single<AnixPlayerConfigResponse> anixPlayer();`
- `@GET("config/toggles")`
  - `Single<TogglesResponse> toggles(@Query("version_code") int versionCode, @Query("is_beta") boolean beta, @Query("is_api_alt") boolean shouldUseMirrorUrls, @Query("token") String token);`
- `@GET("config/urls")`
  - `Single<ConfigUrlsResponse> urls(@Query("version_code") int versionCode, @Query("is_beta") boolean beta, @Query("token") String token);`

### DiscoverApi
- `@POST("discover/comments")`
  - `Observable<PageableResponse<ReleaseComment>> commentsWeek();`
- `@POST("discover/discussing")`
  - `Observable<PageableResponse<Release>> discussing(@Query("token") String token);`
- `@POST("discover/interesting")`
  - `Observable<PageableResponse<Interesting>> interesting();`
- `@POST("discover/recommendations/{page}")`
  - `Observable<PageableResponse<Release>> recommendations(@Path("page") int page, @Query("previous_page") int previousPage, @Query("token") String token);`
- `@POST("discover/watching/{page}")`
  - `Observable<PageableResponse<Release>> watching(@Path("page") int page, @Query("token") String token);`

### EpisodeApi
- `@GET("episode/target/{releaseId}/{sourceId}/{position}")`
  - `Observable<EpisodeTargetResponse> episodeTarget(@Path("releaseId") long releaseId, @Path("sourceId") long sourceId, @Path("position") int position);`
- `@GET("episode/{releaseId}/{typeId}/{sourceId}")`
  - `Observable<EpisodeResponse> episodes(@Path("releaseId") long releaseId, @Path("typeId") long typeId, @Path("sourceId") long sourceId, @Query("sort") int sort, @Query("token") String token);`
- `@GET("episode/{releaseId}/{typeId}")`
  - `Observable<SourcesResponse> sources(@Path("releaseId") long releaseId, @Path("typeId") long typeId);`
- `@GET("episode/{releaseId}")`
  - `Observable<TypesResponse> types(@Path("releaseId") long releaseId, @Query("token") String token);`
- `@POST("episode/unwatch/{releaseId}/{sourceId}/{position}")`
  - `Observable<EpisodeUnwatchResponse> unwatch(@Path("releaseId") long releaseId, @Path("sourceId") long sourceId, @Path("position") int position, @Query("token") String token);`
- `@POST("episode/unwatch/{releaseId}/{sourceId}")`
  - `Observable<EpisodeUnwatchResponse> unwatch(@Path("releaseId") long releaseId, @Path("sourceId") long sourceId, @Query("token") String token);`
- `@GET("episode/updates/{releaseId}/{page}")`
  - `Observable<PageableResponse<EpisodeUpdate>> updates(@Path("releaseId") long releaseId, @Path("page") int page);`
- `@POST("episode/watch/{releaseId}/{sourceId}/{position}")`
  - `Observable<EpisodeWatchResponse> watch(@Path("releaseId") long releaseId, @Path("sourceId") long sourceId, @Path("position") int position, @Query("token") String token);`
- `@POST("episode/watch/{releaseId}/{sourceId}")`
  - `Observable<EpisodeWatchResponse> watch(@Path("releaseId") long releaseId, @Path("sourceId") long sourceId, @Query("token") String token);`

### ExportApi
- `@POST("export/bookmarks")`
  - `Observable<BookmarksExportResponse> bookmarks(@Query("sort") Integer sort, @Body BookmarksExportRequest bookmarksExportRequest, @Query("token") String token);`

### FavoriteApi
- `@GET("favorite/add/{r_id}")`
  - `Observable<FavoritesResponse> add(@Path("r_id") long id2, @Query("token") String token);`
- `@GET("favorite/delete/{r_id}")`
  - `Observable<FavoritesResponse> delete(@Path("r_id") long id2, @Query("token") String token);`
- `@GET("favorite/all/{page}")`
  - `Observable<PageableResponse<Release>> favorites(@Path("page") int page, @Query("sort") Integer sort, @Query("filter_announce") Integer filterAnnounce, @Query("token") String token);`

### FeedApi
- `@GET("feed/all/{page}")`
  - `Observable<PageableResponse<Article>> feed(@Path("page") int page, @Query("channel_id") Long channelId, @Query("date") int date, @Query("token") String token);`
- `@GET("feed/latest")`
  - `Observable<LatestArticleResponse> latestArticle(@Query("token") String token);`
- `@GET("feed/latest/all/{page}")`
  - `Observable<PageableResponse<Article>> latestArticles(@Path("page") int page, @Query("token") String token);`

### FilterApi
- `@POST("filter/{page}")`
  - `Observable<PageableResponse<Release>> filter(@Path("page") int page, @Body FilterRequest filterRequest, @Query("extended_mode") Boolean extendedMode, @Query("token") String token);`

### HistoryApi
- `@GET("history/add/{r_id}/{s_id}/{position}")`
  - `Observable<HistoryResponse> add(@Path("r_id") long releaseId, @Path("s_id") long sourceId, @Path("position") int position, @Query("token") String token);`
- `@GET("history/delete/{r_id}")`
  - `Observable<HistoryResponse> delete(@Path("r_id") long id2, @Query("token") String token);`
- `@GET("history/{page}")`
  - `Observable<PageableResponse<Release>> history(@Path("page") int page, @Query("token") String token);`

### ImportApi
- `@POST("import/bookmarks")`
  - `Observable<BookmarksImportResponse> bookmarks(@Body BookmarksImportRequest bookmarksImportRequest, @Query("token") String token);`
- `@POST("import/status")`
  - `Observable<BookmarksImportStatusResponse> status(@Query("token") String token);`

### NotificationApi
- `@GET("notification/all/{page}")`
  - `Observable<PageableResponse<ProfileNotification>> all(@Path("page") int page, @Query("token") String token);`
- `@GET("notification/article/comments/{page}")`
  - `Observable<PageableResponse<ProfileArticleCommentNotification>> articleComments(@Path("page") int page, @Query("token") String token);`
- `@GET("notification/articles/{page}")`
  - `Observable<PageableResponse<ProfileArticleNotification>> articles(@Path("page") int page, @Query("token") String token);`
- `@GET("notification/collectionComments/{page}")`
  - `Observable<PageableResponse<ProfileCollectionCommentNotification>> collectionComments(@Path("page") int page, @Query("token") String token);`
- `@GET("notification/count")`
  - `Observable<NotificationCountResponse> count(@Query("token") String token);`
- `@GET("notification/delete/all")`
  - `Observable<Response> deleteAll(@Query("token") String token);`
- `@GET("notification/articleComment/delete/{id}")`
  - `Observable<Response> deleteArticleCommentNotification(@Path("id") long id2, @Query("token") String token);`
- `@GET("notification/article/delete/{id}")`
  - `Observable<Response> deleteArticleNotification(@Path("id") long id2, @Query("token") String token);`
- `@GET("notification/collectionComment/delete/{id}")`
  - `Observable<Response> deleteCollectionCommentNotification(@Path("id") long id2, @Query("token") String token);`
- `@GET("notification/episode/delete/{id}")`
  - `Observable<Response> deleteEpisodeNotification(@Path("id") long id2, @Query("token") String token);`
- `@GET("notification/friend/delete/{id}")`
  - `Observable<Response> deleteFriendNotification(@Path("id") long id2, @Query("token") String token);`
- `@GET("notification/my/article/comment/delete/{id}")`
  - `Observable<Response> deleteMyArticleCommentNotification(@Path("id") long id2, @Query("token") String token);`
- `@GET("notification/my/collection/comment/delete/{id}")`
  - `Observable<Response> deleteMyCollectionCommentNotification(@Path("id") long id2, @Query("token") String token);`
- `@GET("notification/related/release/delete/{id}")`
  - `Observable<Response> deleteRelatedReleaseNotification(@Path("id") long id2, @Query("token") String token);`
- `@GET("notification/releaseComment/delete/{id}")`
  - `Observable<Response> deleteReleaseCommentNotification(@Path("id") long id2, @Query("token") String token);`
- `@GET("notification/episodes/{page}")`
  - `Observable<PageableResponse<ProfileEpisodeNotification>> episodes(@Path("page") int page, @Query("token") String token);`
- `@GET("notification/friends/{page}")`
  - `Observable<PageableResponse<ProfileFriendNotification>> friends(@Path("page") int page, @Query("token") String token);`
- `@GET("notification/read")`
  - `Observable<Response> read(@Query("token") String token);`
- `@GET("notification/related/release/{page}")`
  - `Observable<PageableResponse<ProfileRelatedReleaseNotification>> relatedReleases(@Path("page") int page, @Query("token") String token);`
- `@GET("notification/releaseComments/{page}")`
  - `Observable<PageableResponse<ProfileReleaseCommentNotification>> releaseComments(@Path("page") int page, @Query("token") String token);`

### NotificationPreferenceApi
- `@GET("profile/preference/notification/article/edit")`
  - `Observable<Response> articleNotificationsEdit(@Query("token") String token);`
- `@GET("profile/preference/notification/comment/edit")`
  - `Observable<Response> commentNotificationsEdit(@Query("token") String token);`
- `@GET("profile/preference/notification/episode/edit")`
  - `Observable<Response> episodeNotificationsEdit(@Query("token") String token);`
- `@GET("profile/preference/notification/episode/first/edit")`
  - `Observable<Response> firstEpisodeNotificationsEdit(@Query("token") String token);`
- `@GET("profile/preference/notification/my")`
  - `Observable<NotificationPreferenceResponse> my(@Query("token") String token);`
- `@GET("profile/preference/notification/my/article/comment/edit")`
  - `Observable<Response> myArticleCommentNotificationsEdit(@Query("token") String token);`
- `@GET("profile/preference/notification/my/collection/comment/edit")`
  - `Observable<Response> myCollectionCommentNotificationsEdit(@Query("token") String token);`
- `@GET("profile/preference/notification/release/all/{page}")`
  - `Observable<PageableResponse<Release>> profileReleaseNotificationPreferences(@Path("page") int page, @Query("token") String token);`
- `@GET("profile/preference/notification/release/type/{releaseId}")`
  - `Observable<ProfileReleaseTypeNotificationPreferencesResponse> profileReleaseTypeNotificationPreferences(@Path("releaseId") long releaseId, @Query("token") String token);`
- `@POST("profile/preference/notification/release/type/edit")`
  - `Observable<Response> profileReleaseTypeNotificationPreferencesEdit(@Body ProfileReleaseTypeNotificationPreferencesEditRequest profileReleaseTypeNotificationPreferencesEditRequest, @Query("token") String token);`
- `@POST("profile/preference/notification/status/edit")`
  - `Observable<Response> profileStatusNotificationPreferencesEdit(@Body ProfileStatusNotificationPreferencesEditRequest profileStatusNotificationPreferencesEditRequest, @Query("token") String token);`
- `@POST("profile/preference/notification/type/edit")`
  - `Observable<Response> profileTypeNotificationPreferencesEdit(@Body ProfileTypeNotificationPreferencesEditRequest profileTypeNotificationPreferencesEditRequest, @Query("token") String token);`
- `@GET("profile/preference/notification/related/release/edit")`
  - `Observable<Response> relatedReleaseNotificationsEdit(@Query("token") String token);`
- `@GET("profile/preference/notification/report/process/edit")`
  - `Observable<Response> reportProcessNotificationsEdit(@Query("token") String token);`
- `@GET("profile/preference/notification/selected/releases/edit")`
  - `Observable<Response> selectedReleasesNotificationsEdit(@Query("token") String token);`

### ProfileApi
- `@GET("profile/login/history/all/{id}/{page}")`
  - `Observable<PageableResponse<ChangeLogin>> changeLoginHistory(@Path("id") long profileId, @Path("page") int page, @Query("token") String token);`
- `@GET("profile/info")`
  - `Observable<ProfileInfoResponse> info(@Query("token") String token);`
- `@POST("profile/process/{id}")`
  - `Observable<Response> process(@Path("id") long id2, @Body ProfileProcessRequest profileProcessRequest, @Query("token") String token);`
- `@GET("profile/{id}")`
  - `Observable<ProfileResponse> profile(@Path("id") long id2, @Query("token") String token);`
- `@GET("profile/social/{id}")`
  - `Observable<ProfileSocialResponse> social(@Path("id") long id2, @Query("token") String token);`

### ProfileBadgeApi
- `@GET("profile/preference/badge/edit/{id}")`
  - `Observable<ProfileBadgeResponse> edit(@Path("id") long id2, @Query("token") String token);`
- `@GET("profile/{id}/badge/list")`
  - `Observable<ProfileBadgeSectionsResponse> list(@Path("id") long profileId, @Query("recent") String recent, @Query("token") String token);`
- `@POST("profile/preference/badge/showcase/pin/{id}")`
  - `Observable<ProfileBadgeShowcaseResponse> pinToShowcase(@Path("id") long id2, @Query("token") String token);`
- `@GET("profile/preference/badge/remove")`
  - `Observable<Response> remove(@Query("token") String token);`
- `@POST("profile/preference/badge/showcase/reorder")`
  - `Observable<ProfileBadgeShowcaseResponse> reorderShowcase(@Body ReorderBadgeShowcaseRequest request, @Query("token") String token);`
- `@GET("profile/{id}/badge/list/{categoryId}/{page}")`
  - `Observable<ProfileBadgePageableResponse<Badge>> section(@Path("id") long profileId, @Path("categoryId") long categoryId, @Path("page") int page, @Query("token") String token);`
- `@POST("profile/preference/badge/showcase/unpin/{id}")`
  - `Observable<ProfileBadgeShowcaseResponse> unpinFromShowcase(@Path("id") long id2, @Query("token") String token);`

### ProfileBlockListApi
- `@GET("profile/blocklist/add/{id}")`
  - `Observable<BlockProfileListAddResponse> addToBlockList(@Path("id") long id2, @Query("token") String token);`
- `@GET("profile/blocklist/all/{page}")`
  - `Observable<PageableResponse<Profile>> blockList(@Path("page") int page, @Query("token") String token);`
- `@GET("profile/blocklist/remove/{id}")`
  - `Observable<Response> removeFromBlockList(@Path("id") long id2, @Query("token") String token);`

### ProfileDeletionApi
- `@POST("profile/deletion/cancel")`
  - `Observable<ProfileDeletionResponse> cancel(@Query("token") String token);`
- `@POST("profile/deletion/request")`
  - `Observable<ProfileDeletionResponse> request(@Query("token") String token, @Field("password") String password);`
- `@GET("profile/deletion/status")`
  - `Observable<ProfileDeletionResponse> status(@Query("token") String token);`

### ProfileFriendApi
- `@GET("profile/friend/all/{id}/{page}")`
  - `Observable<PageableResponse<Profile>> friends(@Path("id") long id2, @Path("page") int page, @Query("token") String token);`
- `@GET("profile/friend/recommendations")`
  - `Observable<PageableResponse<Profile>> recommendations(@Query("token") String token);`
- `@GET("profile/friend/request/hide/{id}")`
  - `Observable<Response> requestHide(@Path("id") long id2, @Query("token") String token);`
- `@GET("profile/friend/request/remove/{id}")`
  - `Observable<RemoveFriendRequestResponse> requestRemove(@Path("id") long id2, @Query("token") String token);`
- `@GET("profile/friend/request/send/{id}")`
  - `Observable<SendFriendRequestResponse> requestSend(@Path("id") long id2, @Query("token") String token);`
- `@GET("profile/friend/requests/in/{page}")`
  - `Observable<PageableResponse<Profile>> requestsIn(@Path("page") int page, @Query("token") String token);`
- `@GET("profile/friend/requests/in/last")`
  - `Observable<PageableResponse<Profile>> requestsInLast(@Query("count") int count, @Query("token") String token);`
- `@GET("profile/friend/requests/out/{page}")`
  - `Observable<PageableResponse<Profile>> requestsOut(@Path("page") int page, @Query("token") String token);`
- `@GET("profile/friend/requests/out/last")`
  - `Observable<PageableResponse<Profile>> requestsOutLast(@Query("count") int count, @Query("token") String token);`

### ProfileHealthApi
- `@GET("profile/health/enforcement/account/all/{page}")`
  - `Observable<List<ProfileEnforcement>> account(@Path("page") int page, @Query("token") String token);`
- `@POST("profile/health/enforcement/{id}/appeal")`
  - `Observable<ProfileEnforcementAppealResponse> appeal(@Path("id") long enforcementId, @Body ProfileEnforcementAppealRequest profileEnforcementAppealRequest, @Query("token") String token);`
- `@GET("profile/health/enforcement/content/all/{page}")`
  - `Observable<List<ProfileEnforcement>> content(@Path("page") int page, @Query("token") String token);`
- `@GET("profile/health/enforcement/{id}")`
  - `Observable<ProfileEnforcementResponse> enforcement(@Path("id") long id2, @Query("token") String token);`
- `@GET("profile/health/status")`
  - `Observable<ProfileHealthStatusResponse> status(@Query("token") String token);`

### ProfileListApi
- `@GET("profile/list/add/{status}/{r_id}")`
  - `Observable<ProfileListResponse> add(@Path("status") int status, @Path("r_id") long id2, @Query("token") String token);`
- `@GET("profile/list/delete/{status}/{r_id}")`
  - `Observable<ProfileListResponse> delete(@Path("status") int status, @Path("r_id") long id2, @Query("token") String token);`
- `@GET("profile/list/all/{status}/{page}")`
  - `Observable<PageableResponse<Release>> profileList(@Path("status") int status, @Path("page") int page, @Query("sort") Integer sort, @Query("filter_announce") Integer filterAnnounce, @Query("token") String token);`
- `@GET("profile/list/all/{p_id}/{status}/{page}")`
  - `Observable<PageableResponse<Release>> profileListByProfile(@Path("p_id") long profileId, @Path("status") int status, @Path("page") int page, @Query("sort") Integer sort, @Query("filter_announce") Integer filterAnnounce, @Query("token") String token);`

### ProfilePreferenceApi
- `@GET("profile/preference/avatar/delete")`
  - `Observable<ProfilePreferenceResponse> avatarDelete(@Query("token") String token);`
- `@POST("profile/preference/avatar/edit") @Multipart`
  - `Observable<ProfilePreferenceResponse> avatarEdit(@Query("token") String token, @Part MultipartBody.Part image, @Part("name") RequestBody name);`
- `@POST("profile/preference/email/change")`
  - `Observable<ChangeEmailResponse> changeEmail(@Field("current_email") String currentEmail, @Field("current_password") String currentPassword, @Field("new_email") String newEmail, @Query("token") String token, @Header("API-Version") String apiVersion);`
- `@POST("profile/preference/email/resend")`
  - `Observable<ChangeEmailResendResponse> changeEmailResend(@Field("new_email") String newEmail, @Field("current_email") String currentEmail, @Field("current_password") String currentPassword, @Field("hash") String hash, @Query("token") String token);`
- `@GET("profile/preference/email/verify")`
  - `Observable<ChangeEmailVerifyResponse> changeEmailVerify(@Query("new_email") String newEmail, @Query("code") int code, @Query("hash") String hash, @Query("token") String token);`
- `@POST("profile/preference/login/change")`
  - `Observable<ChangeLoginResponse> changeLogin(@Query("login") String login, @Query("token") String token);`
- `@POST("profile/preference/login/info")`
  - `Observable<ChangeLoginInfoResponse> changeLoginInfo(@Query("token") String token);`
- `@POST("profile/preference/password/change")`
  - `Observable<ChangePasswordResponse> changePassword(@Field("current") String currentPassword, @Field("new") String newPassword, @Query("token") String token);`
- `@POST("profile/preference/login/history/delete")`
  - `Observable<Response> deleteLoginHistory(@Query("token") String token);`
- `@POST("profile/preference/episode-widget/edit")`
  - `Observable<Response> episodeWidgetEdit(@Query("hidden") boolean hidden, @Query("token") String token);`
- `@POST("profile/preference/google/bind")`
  - `Observable<GoogleBindResponse> googleBind(@Field("idToken") String idToken, @Query("token") String token);`
- `@POST("profile/preference/google/unbind")`
  - `Observable<GoogleUnbindResponse> googleUnbind(@Query("token") String token);`
- `@GET("profile/preference/my")`
  - `Observable<ProfilePreferenceResponse> my(@Query("token") String token);`
- `@POST("profile/preference/section/edit")`
  - `Observable<Response> pinSection(@Body SelectPinnedSectionRequest pinSectionRequest, @Query("token") String token);`
- `@POST("profile/preference/privacy/counts/edit")`
  - `Observable<Response> privacyCountsEdit(@Body PrivacyEditRequest privacyEditRequest, @Query("token") String token);`
- `@POST("profile/preference/privacy/friendRequests/edit")`
  - `Observable<Response> privacyFriendRequestsEdit(@Body PrivacyEditRequest privacyEditRequest, @Query("token") String token);`
- `@GET("profile/preference/privacy/incognito/edit")`
  - `Observable<Response> privacyIncognitoEdit(@Query("token") String token);`
- `@POST("profile/preference/privacy/social/edit")`
  - `Observable<Response> privacySocialEdit(@Body PrivacyEditRequest privacyEditRequest, @Query("token") String token);`
- `@POST("profile/preference/privacy/stats/edit")`
  - `Observable<Response> privacyStatsEdit(@Body PrivacyEditRequest privacyEditRequest, @Query("token") String token);`
- `@POST("profile/preference/themes/edit")`
  - `Observable<ProfileSelectThemeResponse> selectTheme(@Body SelectThemeRequest selectThemeRequest, @Query("token") String token);`
- `@GET("profile/preference/social")`
  - `Observable<ProfileSocialResponse> social(@Query("token") String token);`
- `@POST("profile/preference/social/edit")`
  - `Observable<SocialEditResponse> socialPagesEdit(@Body SocialPagesEditRequest editPreferenceSocialPagesRequest, @Query("token") String token);`
- `@POST("profile/preference/status/edit")`
  - `Observable<ProfilePreferenceResponse> statusEdit(@Body StatusEditRequest editPreferenceStatusRequest, @Query("token") String token);`
- `@POST("profile/preference/telegram/bind")`
  - `Observable<TelegramBindResponse> telegramBind(@Field("idToken") String idToken, @Query("token") String token);`
- `@POST("profile/preference/telegram/unbind")`
  - `Observable<TelegramUnbindResponse> telegramUnbind(@Query("token") String token);`
- `@POST("profile/preference/vk/bind")`
  - `Observable<VkBindResponse> vkBind(@Field("accessToken") String accessToken, @Query("token") String token);`
- `@POST("profile/preference/vk/unbind")`
  - `Observable<VkUnbindResponse> vkUnbind(@Query("token") String token);`
- `@POST("profile/preference/yandex/bind")`
  - `Observable<YandexBindResponse> yandexBind(@Field("accessToken") String accessToken, @Query("token") String token);`
- `@POST("profile/preference/yandex/unbind")`
  - `Observable<YandexUnbindResponse> yandexUnbind(@Query("token") String token);`

### ProfileReleaseVoteApi
- `@GET("/profile/vote/release/unvoted/{page}")`
  - `Observable<PageableResponse<Release>> allReleaseUnvoted(@Path("page") int page, @Query("token") String token);`
- `@GET("/profile/vote/release/voted/{p_id}/{page}")`
  - `Observable<PageableResponse<Release>> allReleaseVoted(@Path("p_id") long profileId, @Path("page") int page, @Query("sort") Integer sort, @Query("token") String token);`
- `@GET("/profile/vote/release/unvoted/last")`
  - `Observable<PageableResponse<Release>> lastReleaseUnvoted(@Query("token") String token);`

### ProfileRoleListApi
- `@GET("role/all/{page}/{role_id}")`
  - `Observable<PageableResponse<ProfileRole>> all(@Path("page") int page, @Path("role_id") long roleId, @Query("token") String token);`

### RelatedApi
- `@GET("related/{relatedId}/{page}")`
  - `Observable<PageableResponse<Release>> related(@Path("relatedId") long relatedId, @Path("page") int page, @Query("token") String token, @Header("API-Version") String apiVersion);`

### ReleaseApi
- `@GET("release/{r_id}/badges/{page}")`
  - `Observable<PageableResponse<Badge>> badges(@Path("r_id") long id2, @Path("page") int page, @Query("token") String token);`
- `@GET("release/vote/delete/{r_id}")`
  - `Observable<DeleteVoteReleaseResponse> deleteVote(@Path("r_id") long id2, @Query("token") String token);`
- `@GET("release/random")`
  - `Observable<ReleaseResponse> random(@Query("extended_mode") boolean extendedMode, @Query("token") String token);`
- `@GET("release/collection/{id}/random")`
  - `Observable<ReleaseResponse> randomCollection(@Path("id") long collectionId, @Query("extended_mode") boolean extendedMode, @Query("token") String token);`
- `@GET("release/random/favorite")`
  - `Observable<ReleaseResponse> randomFavorite(@Query("extended_mode") boolean extendedMode, @Query("token") String token);`
- `@GET("release/random/profile/list/{p_id}/{status}")`
  - `Observable<ReleaseResponse> randomProfileList(@Path("p_id") long profileId, @Path("status") int status, @Query("extended_mode") boolean extendedMode, @Query("token") String token);`
- `@GET("release/{r_id}")`
  - `Observable<ReleaseResponse> release(@Path("r_id") long id2, @Query("extended_mode") boolean extendedMode, @Query("token") String token);`
- `@GET("release/vote/add/{r_id}/{vote}")`
  - `Observable<VoteReleaseResponse> vote(@Path("r_id") long id2, @Path("vote") int vote, @Query("token") String token);`

### ReleaseCommentApi
- `@POST("release/comment/add/{releaseId}")`
  - `Observable<CommentAddResponse<ReleaseComment>> add(@Path("releaseId") long releaseId, @Body CommentAddRequest commentAddRequest, @Query("token") String token);`
- `@GET("release/comment/{releaseId}")`
  - `Observable<ReleaseComment> comment(@Path("releaseId") long releaseId, @Query("token") String token);`
- `@GET("release/comment/all/{releaseId}/{page}")`
  - `Observable<PageableResponse<ReleaseComment>> comments(@Path("releaseId") long releaseId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@GET("release/comment/delete/{commentId}")`
  - `Observable<CommentDeleteResponse> delete(@Path("commentId") long commentId, @Query("token") String token);`
- `@POST("release/comment/edit/{commentId}")`
  - `Observable<CommentEditResponse> edit(@Path("commentId") long commentId, @Body CommentEditRequest commentEditRequest, @Query("token") String token);`
- `@POST("release/comment/process/{commentId}")`
  - `Observable<Response> process(@Path("commentId") long commentId, @Body CommentProcessRequest commentProcessRequest, @Query("token") String token);`
- `@GET("release/comment/all/profile/{p_id}/{page}")`
  - `Observable<PageableResponse<ReleaseComment>> profileComments(@Path("p_id") long profileId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@POST("release/comment/replies/{commentId}/{page}")`
  - `Observable<PageableResponse<ReleaseComment>> replies(@Path("commentId") long commentId, @Path("page") int page, @Query("sort") int sort, @Query("token") String token);`
- `@GET("release/comment/vote/{commentId}/{vote}")`
  - `Observable<Response> vote(@Path("commentId") long commentId, @Path("vote") int vote, @Query("token") String token);`
- `@GET("release/comment/votes/{commentId}/{page}")`
  - `Observable<PageableResponse<Profile>> votes(@Path("commentId") long commentId, @Path("page") int page, @Query("sort") Integer sort, @Query("token") String token);`

### ReleaseStreamingPlatformApi
- `@GET("release/streaming/platform/{releaseId}")`
  - `Observable<PageableResponse<ReleaseStreamingPlatform>> releaseStreamingPlatform(@Path("releaseId") long releaseId);`

### ReleaseVideoApi
- `@GET("/video/release/categories")`
  - `Observable<ReleaseVideoCategoriesResponse> categories();`
- `@GET("/video/release/{releaseId}/category/{categoryId}/{page}")`
  - `Observable<PageableResponse<ReleaseVideo>> category(@Path("releaseId") long releaseId, @Path("categoryId") long categoryId, @Path("page") int page);`
- `@GET("/video/release/{releaseId}")`
  - `Observable<ReleaseVideosResponse> main(@Path("releaseId") long releaseId);`
- `@GET("/video/profile/{p_id}/{page}")`
  - `Observable<PageableResponse<ReleaseVideo>> profileVideo(@Path("p_id") long profileId, @Path("page") int page, @Query("token") String token);`
- `@GET("/video/release/{releaseId}/{page}")`
  - `Observable<PageableResponse<ReleaseVideo>> video(@Path("releaseId") long releaseId, @Path("page") int page);`

### ReleaseVideoAppealApi
- `@POST("/video/appeal/add")`
  - `Observable<ReleaseVideoAppealResponse> add(@Body ReleaseVideoAppealRequest releaseVideoAppealRequest, @Query("token") String token);`
- `@GET("/video/appeal/profile/{page}")`
  - `Observable<PageableResponse<ReleaseVideo>> appeals(@Path("page") int page, @Query("token") String token);`
- `@GET("/video/appeal/profile/last")`
  - `Observable<PageableResponse<ReleaseVideo>> appeals(@Query("token") String token);`
- `@POST("/video/appeal/delete/{appealId}")`
  - `Observable<ReleaseVideoAppealResponse> delete(@Path("appealId") long appealId, @Query("token") String token);`

### ReleaseVideoFavoriteApi
- `@GET("releaseVideoFavorite/add/{r_id}")`
  - `Observable<FavoritesResponse> add(@Path("r_id") long id2, @Query("token") String token);`
- `@GET("releaseVideoFavorite/delete/{r_id}")`
  - `Observable<FavoritesResponse> delete(@Path("r_id") long id2, @Query("token") String token);`
- `@GET("/releaseVideoFavorite/all/{p_id}/{page}")`
  - `Observable<PageableResponse<ReleaseVideo>> favorites(@Path("p_id") long profileId, @Path("page") int page, @Query("token") String token);`

### ReportApi
- `@POST("report/article")`
  - `Observable<ReportResponse> article(@Body ReportRequest<Long> reportRequest, @Query("token") String token);`
- `@POST("report/comment/article")`
  - `Observable<ReportResponse> articleComment(@Body ReportRequest<Long> reportRequest, @Query("token") String token);`
- `@GET("report/comment/article/reasons")`
  - `Observable<List<ReportReason>> articleCommentsReasons(@Query("token") String token);`
- `@GET("report/article/reasons")`
  - `Observable<List<ReportReason>> articleReasons(@Query("token") String token);`
- `@POST("report/channel")`
  - `Observable<ReportResponse> channel(@Body ReportRequest<Long> reportRequest, @Query("token") String token);`
- `@GET("report/channel/reasons")`
  - `Observable<List<ReportReason>> channelReasons(@Query("token") String token);`
- `@POST("report/collection")`
  - `Observable<ReportResponse> collection(@Body ReportRequest<Long> reportRequest, @Query("token") String token);`
- `@POST("report/comment/collection")`
  - `Observable<ReportResponse> collectionComment(@Body ReportRequest<Long> reportRequest, @Query("token") String token);`
- `@GET("report/comment/collection/reasons")`
  - `Observable<List<ReportReason>> collectionCommentsReasons(@Query("token") String token);`
- `@GET("report/collection/reasons")`
  - `Observable<List<ReportReason>> collectionReasons(@Query("token") String token);`
- `@POST("report/episode")`
  - `Observable<ReportResponse> episode(@Body ReportRequest<Episode> reportRequest, @Query("token") String token);`
- `@GET("report/episode/reasons")`
  - `Observable<List<ReportReason>> episodeReasons(@Query("token") String token);`
- `@POST("report/profile")`
  - `Observable<ReportResponse> profile(@Body ReportRequest<Long> reportRequest, @Query("token") String token);`
- `@GET("report/profile/reasons")`
  - `Observable<List<ReportReason>> profileReasons(@Query("token") String token);`
- `@POST("report/release")`
  - `Observable<ReportResponse> release(@Body ReportRequest<Long> reportRequest, @Query("token") String token);`
- `@POST("report/comment/release")`
  - `Observable<ReportResponse> releaseComment(@Body ReportRequest<Long> reportRequest, @Query("token") String token);`
- `@GET("report/comment/release/reasons")`
  - `Observable<List<ReportReason>> releaseCommentsReasons(@Query("token") String token);`
- `@GET("report/release/reasons")`
  - `Observable<List<ReportReason>> releaseReasons(@Query("token") String token);`

### ScheduleApi
- `@GET("schedule")`
  - `Observable<ScheduleResponse> schedule();`

### SearchApi
- `@POST("search/articles/{page}")`
  - `Observable<PageableResponse<Article>> articleSearch(@Path("page") int page, @Body ArticlesSearchRequest articlesSearchRequest, @Query("token") String token);`
- `@POST("search/channels/{page}")`
  - `Observable<PageableResponse<Channel>> channelSearch(@Path("page") int page, @Body ChannelsSearchRequest channelsSearchRequest, @Query("token") String token);`
- `@POST("search/channel/{c_id}/subscribers/{page}")`
  - `Observable<PageableResponse<ChannelProfile>> channelSubscribersSearch(@Path("c_id") long channelId, @Path("page") int page, @Body SearchRequest searchRequest, @Query("token") String token);`
- `@POST("search/collections/{page}")`
  - `Observable<PageableResponse<Collection>> collectionSearch(@Path("page") int page, @Body SearchRequest searchRequest, @Query("token") String token);`
- `@POST("search/favoriteCollections/{page}")`
  - `Observable<PageableResponse<Collection>> favoriteCollectionsSearch(@Path("page") int page, @Body SearchRequest searchRequest, @Query("token") String token);`
- `@POST("search/favorites/{page}")`
  - `Observable<PageableResponse<Release>> favoritesSearch(@Path("page") int page, @Body SearchRequest searchRequest, @Query("token") String token);`
- `@POST("search/feed/{page}")`
  - `Observable<FeedSearchResponse> feedSearch(@Path("page") int page, @Body SearchRequest searchRequest, @Query("token") String token);`
- `@POST("search/history/{page}")`
  - `Observable<PageableResponse<Release>> historySearch(@Path("page") int page, @Body SearchRequest searchRequest, @Query("token") String token);`
- `@POST("search/profileCollections/{p_id}/{page}")`
  - `Observable<PageableResponse<Collection>> profileCollectionSearch(@Path("p_id") long profileId, @Path("page") int page, @Body SearchRequest searchRequest, @Query("release_id") long releaseId, @Query("token") String token);`
- `@POST("search/profile/list/{status}/{page}")`
  - `Observable<PageableResponse<Release>> profileListSearch(@Path("status") int status, @Path("page") int page, @Body SearchRequest searchRequest, @Query("token") String token);`
- `@POST("search/profiles/{page}")`
  - `Observable<PageableResponse<Profile>> profileSearch(@Path("page") int page, @Body SearchRequest searchRequest, @Query("token") String token);`
- `@POST("search/releases/{page}")`
  - `Observable<ReleaseSearchResponse> releaseSearch(@Path("page") int page, @Body SearchRequest searchRequest, @Query("token") String token, @Header("API-Version") String apiVersion);`

### TypeApi
- `@GET("type/{typeId}/channel")`
  - `Observable<TypeChannelResponse> channel(@Path("typeId") long typeId, @Query("token") String token);`
- `@GET("type/widget/hide/{typeId}")`
  - `Observable<Response> hideWidget(@Path("typeId") long typeId, @Query("permanent") boolean permanent, @Query("token") String token);`
- `@GET("type/pin/{releaseId}/{typeId}")`
  - `Observable<Response> pin(@Path("releaseId") long releaseId, @Path("typeId") long typeId, @Query("token") String token);`
- `@GET("type/all")`
  - `Observable<TypeResponse> types(@Query("token") String token);`
- `@GET("type/widget/unhide/{typeId}")`
  - `Observable<Response> unhideWidget(@Path("typeId") long typeId, @Query("token") String token);`
- `@GET("type/unpin/{releaseId}/{typeId}")`
  - `Observable<Response> unpin(@Path("releaseId") long releaseId, @Path("typeId") long typeId, @Query("token") String token);`

---

#### Приложение B. Инвентарь моделей данных

Механически извлечённые поля классов (`database/entity`, `network/request`, `network/response`).

### Entity models (97 files)

#### CustomFilter
- `int genresMatchingMode`
- `long id`
- `boolean isGenresExcludeModeEnabled`
- `List<String> selectedAgeRatings`
- `Long selectedCategoryId`
- `Integer selectedEndYear`
- `Integer selectedEpisodeDuration`
- `Integer selectedEpisodes`
- `List<String> selectedGenres`
- `List<String> selectedProfileListExclusions`
- `Integer selectedSeason`
- `Integer selectedSort`
- `Integer selectedStartYear`
- `Long selectedStatusId`
- `List<String> selectedTypes`
- `String selectedStudio`
- `String selectedSource`
- `String selectedCountry`
- `EmptyList emptyList`
- `return true`
- `return false`
- `long j`

#### Search
- `String TYPE_CHANNELS`
- `String TYPE_COLLECTION`
- `String TYPE_PROFILE`
- `String TYPE_RELEASE`
- `long id`
- `long tsLastRequest`
- `String type`
- `String query`
- `return true`
- `return false`
- `long j`

#### SuperMenu
- `int backgroundColor`
- `int color`
- `int icon`
- `long id`
- `boolean newDot`
- `String title`

#### Torlook
- `String title`
- `String link`
- `String size`
- `String date`
- `String trackerDomain`
- `String trackerIcon`
- `String seedCount`
- `String leechCount`
- `String magnetLink`

#### User
- `long id`
- `String name`
- `String avatar`
- `return true`
- `long j`

#### Vote
- `int VOTE_MINUS`
- `int VOTE_NONE`
- `int VOTE_PLUS`
- `String ip`
- `long timestamp`
- `int vote`

#### article/Article
- `ProfileSlim author`
- `Channel channel`
- `long commentCount`
- `boolean containsRepostArticle`
- `long creationDate`
- `boolean hasDeleteEnforcement`
- `long id`
- `boolean isDeleted`
- `boolean isMuted`
- `boolean isPinned`
- `boolean isSigned`
- `long lastUpdateDate`
- `ArticlePayload payload`
- `PopularComment popularComment`
- `Article repostArticle`
- `long repostCount`
- `int vote`
- `int voteCount`
- `String text`
- `boolean z`
- `return null`
- `int i`
- `return size`
- `return article`
- `return true`
- `return false`
- `return false`
- `ProfileSlim profileSlim`
- `ProfileSlim profileSlim2`
- `return false`
- `PopularComment popularComment`
- `PopularComment popularComment2`
- `Channel channel`
- `return channel`
- `return null`
- `ArticlePayload articlePayload`
- `return articlePayload`
- `return null`

#### article/ArticleCompact
- `ChannelCompact channel`
- `long creationDate`
- `long id`
- `long lastUpdateDate`
- `ArticlePayload payload`
- `ChannelCompact channelCompact`
- `return channelCompact`
- `return null`
- `ArticlePayload articlePayload`
- `return articlePayload`
- `return null`

#### channel/Channel
- `int AUTO_HIDE_THRESHOLD`
- `int MAX_ARTICLE_COUNT`
- `int MIN_ARTICLE_COUNT`
- `int PERIOD_24H`
- `int PERIOD_3DAYS`
- `int PERIOD_7DAYS`
- `int SORT_CHRONOLOGY`
- `int SORT_POPULARITY`
- `int articleCount`
- `String avatar`
- `Long badgeId`
- `String badgeName`
- `Integer badgeType`
- `String badgeUrl`
- `Long blockExpireDate`
- `String blockReason`
- `Long blogProfileId`
- `String cover`
- `long creationDate`
- `int episodeChannelWidgetSort`
- `long id`
- `boolean isArticleSuggestionEnabled`
- `boolean isBlocked`
- `boolean isBlog`
- `boolean isCommentingEnabled`
- `boolean isDeleted`
- `boolean isLinkedToType`
- `boolean isMuted`
- `boolean isPermBlocked`
- `boolean isSubscribed`
- `boolean isVerified`
- `long lastArticleDate`
- `long lastUpdateDate`
- `int permission`
- `int recentArticleCount`
- `int subscriberCount`
- `String title`
- `String description`
- `boolean isEpisodeChannelWidgetEnabled`
- `int episodeChannelWidgetPopularityPeriod`
- `int episodeChannelWidgetArticleCount`
- `Long l`

#### channel/ChannelBlock
- `long addedDate`
- `long expireDate`
- `boolean isPermBlocked`
- `boolean isReasonShowingEnabled`
- `String reason`

#### channel/ChannelCompact
- `String avatar`
- `Long blogProfileId`
- `String cover`
- `String description`
- `long id`
- `boolean isBlog`
- `boolean isCommentingEnabled`
- `boolean isDeleted`
- `int permission`
- `String title`

#### channel/ChannelLastSeen
- `long channelId`
- `long lastSeenArticleDate`
- `return true`
- `return false`
- `long j`
- `long j2`

#### channel/EditorChannel
- `String avatar`
- `long id`
- `boolean isBlog`
- `int subscriberCount`
- `String title`

#### collection/Collection
- `long commentCount`
- `long creationDate`
- `Profile creator`
- `boolean delete`
- `int favoriteCount`
- `long id`
- `boolean isFavorite`
- `boolean isPrivate`
- `long lastUpdateDate`
- `String title`
- `String description`
- `String image`
- `List<Release> releases`
- `return true`
- `return false`

#### collection/CollectionCompact
- `long id`
- `String image`
- `String title`

#### comment/Comment
- `long id`
- `boolean isDeleted`
- `boolean isEdited`
- `boolean isReply`
- `boolean isSpoiler`
- `int likesCount`
- `Long parentCommentId`
- `T profile`
- `long replyCount`
- `long timestamp`
- `int type`
- `int vote`
- `int voteCount`
- `String message`
- `boolean canLike`
- `return true`
- `return false`
- `T t`
- `return t`
- `return null`
- `long j`

#### comment/CommentCompact
- `String embeddableDescription`
- `long id`
- `boolean isSpoiler`
- `String message`
- `ProfileSlim profile`
- `String str`
- `return str`
- `return null`
- `ProfileSlim profileSlim`
- `return profileSlim`
- `return null`

#### comment/CommentWeek
- `long id`
- `boolean isEdited`
- `boolean isSpoiler`
- `String message`
- `Profile profile`
- `Release release`
- `long timestamp`
- `int voteCount`
- `return true`
- `return false`
- `Profile profile`
- `return profile`
- `return null`
- `Release release`
- `return release`
- `return null`
- `long j`

#### comment/PopularComment
- `long id`
- `String message`
- `ProfileSlim profile`
- `long timestamp`
- `int voteCount`
- `String str`
- `return str`
- `return null`
- `ProfileSlim profileSlim`
- `return profileSlim`
- `return null`

#### comment/article/ArticleComment
- `Article article`
- `Article article`
- `return article`
- `return null`

#### comment/article/ArticleCommentCompact
- `ArticleCompact article`
- `String embeddableDescription`
- `long embeddableId`
- `String embeddableTitle`

#### comment/collection/CollectionComment
- `Collection collection`
- `return true`
- `Collection collection`
- `return collection`
- `return null`

#### comment/collection/CollectionCommentCompact
- `CollectionCompact collection`
- `long embeddableId`
- `String embeddableTitle`

#### comment/release/ReleaseComment
- @JsonProperty("posted_at_episode") `Integer postedAtEpisode`
- `Release release`
- `return true`
- `return titleRu`
- `Release release`
- `return release`
- `return null`

#### comment/release/ReleaseCommentCompact
- `long embeddableId`
- `String embeddableTitle`
- `ReleaseCompact release`

#### episode/Episode
- `long addedDate`
- `long id`
- `boolean iframe`
- `boolean isFiller`
- `boolean isWatched`
- `String name`
- `long playbackPosition`
- `int position`
- `int quality`
- `Release release`
- `long releaseId`
- `Source source`
- `long sourceId`
- `String url`
- `return true`
- `return false`
- `int iHashCode`
- `int iHashCode2`
- `long j`
- `Release release`
- `long j2`
- `Source source`
- `long j3`
- `return false`
- `return true`
- `return false`
- `return false`
- `return true`

#### episode/EpisodeCompact
- `String name`
- `ReleaseCompact release`
- `SourceCompact source`

#### episode/EpisodeUpdate
- `long lastEpisodeSourceUpdateId`
- `long lastEpisodeTypeUpdateId`
- `long lastEpisodeUpdateDate`
- `String lastEpisodeUpdateName`
- `String lastEpisodeSourceUpdateName`
- `String lastEpisodeTypeUpdateName`

#### episode/LastWatchedEpisode
- `long episodeId`
- `long id`
- `long releaseId`
- `long sourceId`
- `long timestamp`
- `long typeId`
- `return true`
- `return false`
- `long j`

#### episode/source/Source
- `long episodesCount`
- `long id`
- `String name`
- `int quality`
- `Type type`
- `return true`
- `return false`
- `Type type`
- `return type`
- `return null`
- `long j`

#### episode/source/SourceCompact
- `String name`
- `TypeCompact type`

#### episode/type/Type
- `long episodesCount`
- `long id`
- `boolean isSub`
- `boolean pinned`
- `int quality`
- `long viewCount`
- `String name`
- `String icon`
- `String workers`
- `return true`
- `return false`
- `long j`

#### episode/type/TypeCompact
- `String name`

#### notification/ProfileCommentNotification
- `T comment`
- `T parentComment`
- `T t`
- `return t`
- `return null`
- `T t`
- `return t`
- `return null`

#### notification/ProfileNotification
- `long id`
- `boolean isNew`
- `boolean isPushed`
- `long timestamp`
- `return true`
- `long j`

#### notification/SilentPush
- `int TYPE_API_URL`
- `int type`

#### notification/article/ProfileArticleNotification
- `ArticleCompact article`
- `return true`
- `ArticleCompact articleCompact`
- `return articleCompact`
- `return null`

#### notification/article/ProfileMyArticleCommentNotification
- `ArticleCommentCompact comment`
- `ArticleCommentCompact articleCommentCompact`
- `return articleCommentCompact`
- `return null`

#### notification/collection/ProfileMyCollectionCommentNotification
- `CollectionCommentCompact comment`
- `CollectionCommentCompact collectionCommentCompact`
- `return collectionCommentCompact`
- `return null`

#### notification/episode/ProfileEpisodeNotification
- `EpisodeCompact episode`
- `return true`
- `EpisodeCompact episodeCompact`
- `return episodeCompact`
- `return null`

#### notification/friend/ProfileFriendNotification
- `ProfileSlim byProfile`
- `Status status`
- `int value`
- `return $ENTRIES`
- `ProfileSlim profileSlim`
- `return profileSlim`
- `return null`
- `Status status`
- `return status`
- `return null`

#### notification/related/ProfileRelatedReleaseNotification
- `ReleaseCompact release`
- `ReleaseCompact releaseCompact`
- `return releaseCompact`
- `return null`

#### notification/silent/ApiSilentPush
- @SerializedName("api_url") `String apiUrl`
- @SerializedName("api_alt_url") `String shouldUseMirrorUrlsUrl`

#### preference/ProfileReleaseTypeNotificationPreference
- `Type type`
- `return true`
- `Type type`
- `return type`
- `return null`

#### preference/ProfileStatusNotificationPreference
- `Status status`
- `int value`
- `return $ENTRIES`
- `return true`
- `Status status`
- `return status`
- `return null`

#### preference/ProfileTypeNotificationPreference
- `Type type`
- `return true`
- `Type type`
- `return type`
- `return null`

#### profile/AvailableTheme
- `long id`
- `String name`

#### profile/Badge
- `int TYPE_ANIMATION`
- `int TYPE_STATIC`
- `BadgeAward award`
- `String badgeUrl`
- `BadgeCategory category`
- `String description`
- `long id`
- `String imageMediumUrl`
- `String imageSmallUrl`
- `Boolean isAvailable`
- `boolean isOwned`
- `boolean isSelected`
- `boolean isShowcased`
- `String name`
- `Double ownershipPercentage`
- `String rarity`
- `long timestamp`
- `int type`
- `String str`
- `return str`
- `return null`
- `String str`
- `return str`
- `String str`
- `return str`
- `return null`
- `String str`
- `return str`

#### profile/BadgeAward
- `String TRIGGER_CLAIM_CODE`
- `String TRIGGER_EPISODE_WATCHED`
- `String TRIGGER_MANUAL`
- `String TRIGGER_PROFILE_LIST_STATUS`
- `String episodeName`
- `Integer profileListStatus`
- `Long releaseId`
- `String releaseImage`
- `String releaseTitle`
- `String trigger`

#### profile/BadgeCategory
- `long id`
- `String title`

#### profile/BadgeSection
- `List<Badge> content`
- `long count`
- `long id`
- `String title`

#### profile/ChangeLogin
- `long id`
- `String newLogin`
- `long timestamp`

#### profile/ChannelProfile
- `int PERMISSION_ADMINISTRATOR`
- `int PERMISSION_CREATOR`
- `int PERMISSION_MEMBER`
- `Long blockExpireDate`
- `String blockReason`
- `long channelId`
- `boolean isBlocked`
- `boolean isPermBlocked`
- `int permission`
- `long permissionCreationDate`

#### profile/Profile
- `long ADMINISTRATOR`
- `long DEVELOPER`
- `long MEMBER`
- `long MODERATOR`
- `long NONE`
- `long RELEASER`
- `Badge badge`
- `long badgeCount`
- `Long badgeId`
- `String badgeName`
- `Integer badgeType`
- `String badgeUrl`
- `List<Badge> badgesPreview`
- `long banExpires`
- `String banReason`
- `long blockListAddedDate`
- `int collectionCount`
- `List<Collection> collectionsPreview`
- `int commentCount`
- @JsonSubTypes({@JsonSubTypes.Type(name = "release", value = ReleaseComment.class), @JsonSubTypes.Type(name = "collection", value = CollectionComment.class), @JsonSubTypes.Type(name = NotificationsUiController.TYPE_ARTICLE, value = ArticleComment.class)}) @JsonTypeInfo(property = "commentType", use = JsonTypeInfo.Id.NAME) `List<? extends Comment<? extends ProfileCompact>> commentsPreview`
- `int completedCount`
- `long deletionDeleteAt`
- `long deletionRequestedAt`
- `int droppedCount`
- `int favoriteCount`
- `int friendCount`
- `FriendStatus friendStatus`
- `List<Profile> friendsPreview`
- `List<Release> history`
- `int holdOnCount`
- `long id`
- `boolean isBanned`
- `boolean isBlocked`
- `boolean isCommentNotificationsEnabled`
- `boolean isCountsHidden`
- `boolean isDeleted`
- `boolean isDeletionRequested`
- `boolean isEpisodeNotificationsEnabled`
- `boolean isFirstEpisodeNotificationEnabled`
- `boolean isFriendRequestsDisallowed`
- `boolean isGoogleBound`
- `boolean isIncognito`
- `boolean isLoginChanged`
- `boolean isMeBlocked`
- `boolean isOnline`
- `boolean isPermBanned`
- `boolean isSocial`
- `boolean isSocialHidden`
- `boolean isSponsor`
- `boolean isStatsHidden`
- `boolean isTelegramBound`
- `boolean isVerified`
- `boolean isVkBound`
- `boolean isYandexBound`
- `long lastActivityTime`
- `int pinnedSectionId`
- `int planCount`
- `List<ProfileGenre> preferredAudiences`
- `List<ProfileGenre> preferredGenres`
- `List<ProfileGenre> preferredThemes`
- `long privilegeLevel`
- `int ratingScore`
- `long registerDate`
- `List<ReleaseVideo> releaseVideosPreview`
- `List<RoleDto> roles`
- `long sponsorshipExpires`
- `Boolean themeAnimationEnabled`
- `String themeAnimationSpeed`
- `Float themeBackgroundAlpha`
- `String themeBackgroundMode`
- `String themeBackgroundUrl`
- `Boolean themeEnabled`
- `String themeGradientAngle`
- `String themeGradientEndColor`
- `String themeGradientStartColor`
- `Float themeIconAlpha`
- `String themeIconColor`
- `String themeIconDensity`
- `String themeIconResName`
- `String themeIconSize`
- `String themeIconUrl`
- `int videoCount`
- `int vote`
- `List<Release> votes`
- `List<ProfileWatchDynamics> watchDynamics`
- `long watchedEpisodeCount`
- `long watchedTime`
- `int watchingCount`
- `String login`
- `String password`
- `String avatar`
- `String status`
- `String vkPage`
- `String tgPage`
- `String instPage`
- `String ttPage`
- `String discordPage`
- `int value`
- `return $ENTRIES`
- `Boolean bool`
- `EmptyList emptyList`
- `return true`
- `return false`
- `long j`

#### profile/ProfileCompact
- @JsonProperty("badge_id") `Long badgeId`
- @JsonProperty("badge_name") `String badgeName`
- @JsonProperty("badge_type") `Integer badgeType`
- @JsonProperty("badge_url") `String badgeUrl`
- `long banExpires`
- `String banReason`
- `long id`
- `boolean isBanned`
- `boolean isSponsor`
- `boolean isVerified`
- `long privilegeLevel`
- `String login`
- `String avatar`

#### profile/ProfileGenre
- `String name`
- `int percentage`

#### profile/ProfileRole
- `boolean isOnline`

#### profile/ProfileSlim
- `String avatar`
- `long id`
- `String login`

#### profile/ProfileToken
- `long id`
- `String token`

#### profile/ProfileWatchDynamics
- `int count`
- `int day`
- `long id`
- `long timestamp`
- `Locale locale`

#### profile/RoleDto
- `long id`
- `String name`
- `String color`

#### profile/Theme
- `long AUTO_THEME`
- `long NO_THEME_ID`
- `boolean themeAnimationEnabled`
- `String themeAnimationSpeed`
- `Float themeBackgroundAlpha`
- `String themeBackgroundMode`
- `String themeBackgroundUrl`
- `String themeGradientAngle`
- `String themeGradientEndColor`
- `String themeGradientStartColor`
- `Float themeIconAlpha`
- `String themeIconColor`
- `String themeIconDensity`
- `String themeIconResName`
- `String themeIconSize`
- `String themeIconUrl`
- `long id`
- `String name`
- `boolean themeEnabled`
- `return true`
- `return false`
- `long j`
- `String str`
- `String str2`
- `String str3`
- `String str4`
- `String str5`
- `String str6`
- `Float f`
- `String str7`
- `String str8`
- `String str9`
- `String str10`
- `String str11`
- `Float f2`

#### profile/enforcement/EditEnforcement
- `List<? extends EditEnforcementChange> changes`
- `T entity`
- `Long entityId`
- `List<? extends EditEnforcementChange> list`
- `return false`
- `return true`
- `return false`
- `List<? extends EditEnforcementChange> list`
- `return false`
- `return true`
- `return false`

#### profile/enforcement/EditEnforcementChange
- `boolean newValue`
- `return commentIsSpoiler`
- `boolean newValue`
- `return isDeleted`
- `return null`

#### profile/enforcement/ExpiringEnforcement
- `long expirationTimestamp`

#### profile/enforcement/ProfileEnforcement
- `Long appealExpiresTimestamp`
- `String appealProcessMessage`
- `Long appealProcessTimestamp`
- `AppealStatus appealStatus`
- `Long appealSubmitTimestamp`
- `AppealType appealType`
- `long creationTimestamp`
- @JsonIgnore `EntityType entityType`
- `long id`
- `boolean isRevoked`
- `String reason`
- `Long revocationTimestamp`
- @JsonIgnore `TargetEntityType targetEntityType`
- `return $ENTRIES`
- `return $ENTRIES`
- `return $ENTRIES`
- `return $ENTRIES`

#### release/Category
- `long id`
- `String name`

#### release/Genre
- `long id`
- `String name`

#### release/Interesting
- `long id`
- `boolean isHidden`
- `int type`
- `String title`
- `String description`
- `String image`
- `String action`
- `return true`
- `return false`
- `long j`

#### release/Related
- `long id`
- `List<String> images`
- `long releaseCount`
- `String nameRu`
- `String description`
- `String image`

#### release/Release
- `int ageRating`
- `long airedOnDate`
- `String author`
- `long badgeCount`
- `List<Badge> badgesPreview`
- `int broadcast`
- `boolean canTorlookSearch`
- `boolean canVideoAppeal`
- `Category category`
- `long collectionCount`
- `long commentCount`
- `int commentPerDayCount`
- `List<ReleaseComment> comments`
- `int completedCount`
- `String country`
- `String description`
- `String director`
- `int droppedCount`
- `int duration`
- `EpisodeUpdate episodeLastUpdate`
- `Integer episodesTotal`
- `int favoriteCount`
- `String genres`
- `double grade`
- `int holdOnCount`
- `long id`
- `String image`
- `boolean isAdult`
- `boolean isDeleted`
- `boolean isFavorite`
- `boolean isPlayDisabled`
- `boolean isReleaseTypeNotificationsEnabled`
- `boolean isRuBlocked`
- `boolean isThirdPartyPlatformsDisabled`
- `boolean isViewBlocked`
- `boolean isViewed`
- `long lastSetCompletedDate`
- `long lastSetDroppedDate`
- `long lastSetFavoriteDate`
- `long lastSetHoldOnDate`
- `long lastSetPlanDate`
- `long lastSetViewedDate`
- `long lastSetWatchingDate`
- `Episode lastViewEpisode`
- `String lastViewEpisodeName`
- `String lastViewEpisodeTypeName`
- `long lastViewTimestamp`
- `String note`
- `String noteBackgroundColorDark`
- `String noteBackgroundColorLight`
- `String noteTextColorDark`
- `String noteTextColorLight`
- `int planCount`
- `int profileListStatus`
- `int profileReleaseTypeNotificationPreferenceCount`
- `List<ProfileReleaseTypeNotificationPreference> profileReleaseTypeNotificationPreferences`
- `int rating`
- `List<Release> recommendedReleases`
- `Related related`
- `long relatedCount`
- `List<Release> relatedReleases`
- `String releaseDate`
- `List<String> screenshotImages`
- `int season`
- `String source`
- `ReleaseStatus status`
- `long statusId`
- `String studio`
- `String titleOriginal`
- `String titleRu`
- `String translators`
- `List<ReleaseVideoBanner> videoBanners`
- `int vote1Count`
- `int vote2Count`
- `int vote3Count`
- `int vote4Count`
- `int vote5Count`
- `int voteCount`
- `long votedAt`
- `int watchingCount`
- `String year`
- `String titleAlt`
- `Integer episodesReleased`
- `Integer creationDate`
- `Integer lastUpdateDate`
- `Integer yourVote`
- `Integer myVote`
- `EmptyList emptyList`
- `return true`
- `return false`
- `EmptyList emptyList`
- `return release`

#### release/ReleaseCompact
- `long id`
- `String image`
- `String titleRu`

#### release/ReleaseGenre
- `Genre genre`
- `Release release`

#### release/ReleaseStatus
- `long id`
- `String name`

#### release/ReleaseStreamingPlatform
- `long id`
- `Release release`
- `String name`
- `String icon`
- `String url`
- `Release release`
- `return release`
- `return null`

#### release/video/ReleaseVideo
- `ReleaseVideoCategory category`
- `boolean delete`
- `int favoriteCount`
- `ReleaseVideoHosting hosting`
- `long id`
- `boolean isFavorite`
- `Profile profile`
- `Release release`
- `long timestamp`
- `String title`
- `String image`
- `String url`
- `String playerUrl`
- `Profile profile`
- `return profile`
- `return null`
- `Release release`
- `return release`
- `return null`

#### release/video/ReleaseVideoBanner
- `long ACTION_URL`
- `long ACTION_VIDEO_CATEGORY`
- `long actionId`
- `boolean isNew`
- `String name`
- `String image`
- `String value`

#### release/video/ReleaseVideoBlock
- `ReleaseVideoCategory category`
- `List<? extends ReleaseVideo> videos`

#### release/video/ReleaseVideoCategory
- `long id`
- `String name`

#### release/video/ReleaseVideoHosting
- `long id`
- `String name`
- `String icon`

#### report/ReportReason
- `long id`
- `String name`


### Request models (41 files)

#### DirectLinksRequest
- `String url`
- `return this`

#### articles/ArticleCreateEditRequest
- `boolean isSigned`
- `String payload`
- `Long repostArticleId`

#### articles/ArticleEventRequest
- `Set<Long> articles`
- @JsonProperty("entry_point") `EntryPoint entryPoint`
- `Type type`
- `return $ENTRIES`
- `return $ENTRIES`

#### articles/ArticlesFilterRequest
- `int DATE_DAY`
- `int DATE_MONTH`
- `int DATE_NONE`
- `int DATE_WEEK`
- `int DATE_WHOLE_TIME`
- `int DATE_YEAR`
- `Long channelId`
- `int date`

#### articles/suggestions/ArticleSuggestionCreateEditRequest
- `String payload`

#### articles/suggestions/ArticleSuggestionsFilterRequest
- `long channelId`

#### auth/ConfirmRequest
- `String login`
- `String email`
- `String password`
- `String hash`
- `String code`
- `return confirmRequest`

#### auth/LoginRequest
- `String login`
- `String password`
- `return loginRequest`

#### auth/RegisterRequest
- `String login`
- `String email`
- `String password`
- `return registerRequest`

#### auth/ResendRequest
- `String login`
- `String email`
- `String password`
- `String hash`
- `return resendRequest`

#### bookmarks/BookmarksExportRequest
- `List<Integer> bookmarksExportProfileLists`

#### bookmarks/BookmarksImportRequest
- `HashSet<Long> completed`
- `HashSet<Long> dropped`
- `HashSet<Long> holdOn`
- `HashSet<Long> plans`
- `String selectedImporterName`
- `HashSet<Long> watching`

#### channels/ChannelBlockManageRequest
- `Long expireDate`
- `boolean isBlocked`
- `boolean isPermBlocked`
- `boolean isReasonShowingEnabled`
- `String reason`
- `long targetProfileId`

#### channels/ChannelCreateEditRequest
- `String description`
- `Integer episodeChannelWidgetArticleCount`
- `Integer episodeChannelWidgetPopularityPeriod`
- `Integer episodeChannelWidgetSort`
- `boolean isArticleSuggestionEnabled`
- `boolean isCommentingEnabled`
- `Boolean isEpisodeChannelWidgetEnabled`
- `String title`
- `String str`
- `return str`
- `return null`
- `String str`
- `return str`
- `return null`

#### channels/ChannelPermissionManageRequest
- `Integer permission`
- `long targetProfileId`

#### channels/ChannelPermissionsFilterRequest
- `int permission`

#### channels/ChannelsFilterRequest
- `int SORT_NONE`
- `int SORT_SUBSCRIBER_COUNT`
- `Boolean isBlog`
- `Boolean isSubscribed`
- `Integer permission`
- `Integer sort`

#### collection/CollectionCreateEditRequest
- `String description`
- `boolean isPrivate`
- `List<Long> releases`
- `String title`
- `String str`
- `return str`
- `return null`
- `List<Long> list`
- `return list`
- `return null`
- `String str`
- `return str`
- `return null`

#### collection/CollectionReportRequest
- `String message`
- `long reason`

#### comments/CommentAddRequest
- `String message`
- `Long parentCommentId`
- `Long replyToProfileId`
- `boolean spoiler`

#### comments/CommentEditRequest
- `String message`
- `boolean spoiler`

#### comments/CommentProcessRequest
- `Long banExpires`
- `String banReason`
- `boolean isBanned`
- `boolean isDeleted`
- `boolean isSpoiler`
- `String message`
- `String reason`

#### comments/CommentReportRequest
- `String message`
- `long reason`

#### filter/FilterRequest
- `int GENRES_MODE_ALL`
- `int GENRES_MODE_ANY`
- `int GENRES_MODE_EXCLUDE`
- `int LESS_THAN_13`
- `int MORE_THAN_100`
- `int MORE_THAN_13`
- `int MORE_THAN_26`
- `int SORT_DATE_UPDATE_ASC`
- `int SORT_DATE_UPDATE_DESC`
- `int SORT_GRADE_ASC`
- `int SORT_GRADE_DESC`
- `int SORT_POPULAR_ASC`
- `int SORT_POPULAR_DESC`
- `int SORT_YEAR_ASC`
- `int SORT_YEAR_DESC`
- `Long categoryId`
- `String country`
- `Integer endYear`
- `Integer episodeDurationFrom`
- `Integer episodeDurationTo`
- `Integer episodesFrom`
- `Integer episodesTo`
- `Integer genresMode`
- `boolean isGenresExcludeModeEnabled`
- `Integer season`
- `String source`
- `Integer startYear`
- `Long statusId`
- `String studio`
- `Integer sort`

#### preferences/ProfileReleaseTypeNotificationPreferencesEditRequest
- `Set<Long> profileReleaseTypeNotificationPreferences`
- `long releaseId`

#### preferences/ProfileStatusNotificationPreferencesEditRequest
- `Set<Integer> profileStatusNotificationPreferences`

#### preferences/ProfileTypeNotificationPreferencesEditRequest
- `Set<Long> profileTypeNotificationPreferences`

#### preferences/ReorderBadgeShowcaseRequest
- `List<Long> ids`
- `return true`

#### preferences/SelectPinnedSectionRequest
- `int id`
- `return true`

#### preferences/SelectThemeRequest
- `long id`
- `return true`
- `long j`

#### profile/PrivacyEditRequest
- `int permission`

#### profile/ProfileEnforcementAppealRequest
- `String message`

#### profile/ProfileProcessRequest
- `Long banExpires`
- `String banReason`
- `boolean isBanned`

#### profile/SocialPagesEditRequest
- `String discordPage`
- `String instPage`
- `String tgPage`
- `String ttPage`
- `String vkPage`

#### profile/StatusEditRequest
- `String status`

#### release/ReleaseReportRequest
- `String message`
- `long reason`

#### release/video/ReleaseVideoAppealRequest
- `long categoryId`
- `long releaseId`
- `String title`
- `String url`

#### report/ReportRequest
- `T entityId`
- `String message`
- `long reasonId`

#### search/ArticlesSearchRequest
- `long channelId`
- `String query`

#### search/ChannelsSearchRequest
- `Boolean isBlog`
- `Boolean isSubscribed`
- `Integer permission`
- `String query`

#### search/SearchRequest
- `String query`
- `int searchBy`


### Response models (122 files)

#### AchievementPreview
- `Badge badge`
- `String name`

#### AchievementPreviewResponse
- `AchievementPreview achievement`

#### AchievementResponse
- `int ACHIEVEMENT_NOT_FOUND`
- `int ALREADY_GRANTED`
- `int BADGE_CHANGED`
- `int GRANT_LIMIT_REACHED`
- `int PROFILE_NOT_FOUND`

#### BlockProfileListAddResponse
- `int ALREADY_IN_BLOCKLIST`

#### DirectLinksResponse
- `String default`
- `String q1080p`
- `String q360p`
- `String q480p`
- `String q720p`

#### PageableResponse
- `int INVALID_QUERY`
- `List<? extends T> content`
- `int currentPage`
- `long totalCount`
- `int totalPageCount`
- `return pageableResponse`
- `return pageableResponse`

#### ProfileBadgePageableResponse
- `Profile profile`

#### ProfileBadgeResponse
- `Badge badge`

#### ProfileBadgeSectionsResponse
- `Profile profile`
- `List<Badge> recent`
- `List<BadgeSection> sections`
- `List<Badge> showcased`
- `long totalCount`
- `EmptyList emptyList`

#### ProfileBadgeShowcaseResponse
- `int INVALID_BADGE`
- `int LIMIT_REACHED`

#### ScheduleResponse
- `List<Release> friday`
- `List<Release> monday`
- `List<Release> saturday`
- `List<Release> sunday`
- `List<Release> thursday`
- `List<Release> tuesday`
- `List<Release> wednesday`
- `EmptyList emptyList`

#### SignResponse
- `String sign`

#### SponsorResponse
- `boolean isSponsor`

#### TorlookPageableResponse
- `int INVALID_QUERY`
- `int currentPage`
- `boolean needForce`
- `long totalCount`
- `int totalPageCount`
- `List<? extends T> content`
- `String resultDate`
- `return pageableResponse`
- `return pageableResponse`

#### UserResponse
- `long id`
- `boolean isSponsor`
- `String name`
- `String avatar`

#### articles/ArticleCreateEditResponse
- `int ARTICLE_DELETED`
- `int ARTICLE_LIMIT_REACHED`
- `int ARTICLE_NOT_FOUND`
- `int BLOG_NOT_CREATED`
- `int CHANNEL_BLOCKED`
- `int CHANNEL_CREATOR_BANNED`
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_NOT_OWNED`
- `int INVALID_PAYLOAD`
- `int INVALID_REPOST_ARTICLE`
- `int INVALID_TAGS`
- `int TEMPORARILY_DISABLED`
- `Article article`

#### articles/ArticleDeleteResponse
- `int ARTICLE_DELETED`
- `int ARTICLE_NOT_FOUND`
- `int ARTICLE_NOT_OWNED`

#### articles/ArticleEditPinnedResponse
- `int ARTICLE_DELETED`
- `int ARTICLE_NOT_FOUND`
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_NOT_OWNED`

#### articles/ArticleMuteResponse
- `int ARTICLE_NOT_FOUND`
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_OWNED`

#### articles/ArticleResponse
- `int ARTICLE_DELETED`
- `Article article`

#### articles/ArticleVoteResponse
- `int ARTICLE_DELETED`
- `int INSUFFICIENT_ACCOUNT_AGE`
- `int IN_BLOCKLIST`
- `int NEGATIVE_VOTE_LIMIT_REACHED`

#### articles/EditorAvailableResponse
- `int ARTICLE_LIMIT_REACHED`
- `int BLOG_NOT_CREATED`
- `int CHANNEL_CREATOR_BANNED`
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_NOT_OWNED`
- `int TEMPORARILY_DISABLED`
- `String mediaUploadToken`

#### articles/EditorChannelsResponse
- `List<EditorChannel> channels`

#### articles/LatestArticleResponse
- `Long articleId`

#### articles/suggestions/ArticleSuggestionDeleteResponse
- `int ARTICLE_SUGGESTION_NOT_FOUND`
- `int ARTICLE_SUGGESTION_NOT_OWNED`

#### auth/CheckLoginResponse
- `int INVALID_LOGIN`
- `boolean available`
- `List<String> suggestedLogins`

#### auth/CodeInputResponse
- `Companion INSTANCE`
- `int DEFAULT_CODE_LENGTH`
- `String LONG_CODE_HEADER`
- `int MAX_CODE_LENGTH`
- `int DEFAULT_CODE_LENGTH`
- `String LONG_CODE_HEADER`
- `int MAX_CODE_LENGTH`

#### auth/CodeInputResponseKt
- `return j`

#### auth/FirebaseResponse
- `String topicName`

#### auth/GoogleResponse
- `int EMAIL_ALREADY_TAKEN`
- `int EMAIL_CHANGED`
- `int EMAIL_CHANGED_AND_CODE_ALREADY_SEND`
- `int EMAIL_SERVICE_DISALLOWED`
- `int INVALID_EMAIL`
- `int INVALID_LOGIN`
- `int INVALID_REQUEST`
- `int LOGIN_ALREADY_TAKEN`
- `int NOT_REGISTERED`
- `int TOO_MANY_REGISTRATIONS`
- `Integer codeLength`
- `Long codeTimeLeft`
- `long codeTimestampExpires`
- `String hash`
- `Profile profile`
- `ProfileToken profileToken`
- `List<String> suggestedLogins`

#### auth/ResendResponse
- `int CODE_CANNOT_SEND`
- `int INVALID_EMAIL`
- `int INVALID_HASH`
- `int INVALID_LOGIN`
- `int INVALID_PASSWORD`
- `Integer codeLength`
- `Long codeTimeLeft`
- `long timestampExpires`

#### auth/RestoreResendResponse
- `int CODE_CANNOT_SEND`
- `int INVALID_HASH`
- `int PROFILE_NOT_FOUND`
- `Integer codeLength`
- `Long codeTimeLeft`
- `long timestampExpires`

#### auth/RestoreResponse
- `int CODE_ALREADY_SEND`
- `int CODE_CANNOT_SEND`
- `int PROFILE_NOT_FOUND`
- `Integer codeLength`
- `Long codeTimeLeft`
- `long codeTimestampExpires`
- `String hash`

#### auth/RestoreVerifyResponse
- `int CODE_EXPIRED`
- `int CODE_INVALID`
- `int INVALID_HASH`
- `int INVALID_PASSWORD`
- `int PROFILE_NOT_FOUND`
- `Integer attemptsLeft`
- `Profile profile`
- `ProfileToken profileToken`

#### auth/SignInResponse
- `int INVALID_LOGIN`
- `int INVALID_PASSWORD`
- `Profile profile`
- `ProfileToken profileToken`

#### auth/SignUpResponse
- `int CODE_ALREADY_SEND`
- `int CODE_CANNOT_SEND`
- `int EMAIL_ALREADY_TAKEN`
- `int EMAIL_SERVICE_DISALLOWED`
- `int INVALID_EMAIL`
- `int INVALID_LOGIN`
- `int INVALID_PASSWORD`
- `int LOGIN_ALREADY_TAKEN`
- `int TOO_MANY_REGISTRATIONS`
- `Integer codeLength`
- `Long codeTimeLeft`
- `long codeTimestampExpires`
- `String hash`
- `List<String> suggestedLogins`

#### auth/TelegramResponse
- `int CODE_ALREADY_SEND`
- `int EMAIL_ALREADY_TAKEN`
- `int EMAIL_SERVICE_DISALLOWED`
- `int INVALID_EMAIL`
- `int INVALID_LOGIN`
- `int INVALID_REQUEST`
- `int LOGIN_ALREADY_TAKEN`
- `int NOT_REGISTERED`
- `int TOO_MANY_REGISTRATIONS`
- `Integer codeLength`
- `Long codeTimeLeft`
- `long codeTimestampExpires`
- `String hash`
- `Profile profile`
- `ProfileToken profileToken`
- `List<String> suggestedLogins`

#### auth/VerifyResponse
- `int CODE_EXPIRED`
- `int CODE_INVALID`
- `int EMAIL_ALREADY_TAKEN`
- `int EMAIL_SERVICE_DISALLOWED`
- `int INVALID_EMAIL`
- `int INVALID_HASH`
- `int INVALID_LOGIN`
- `int INVALID_PASSWORD`
- `int LOGIN_ALREADY_TAKEN`
- `int TOO_MANY_REGISTRATIONS`
- `Profile profile`
- `ProfileToken profileToken`
- `List<String> suggestedLogins`

#### auth/VkResponse
- `int CODE_ALREADY_SEND`
- `int EMAIL_ALREADY_TAKEN`
- `int EMAIL_SERVICE_DISALLOWED`
- `int INVALID_EMAIL`
- `int INVALID_LOGIN`
- `int INVALID_REQUEST`
- `int LOGIN_ALREADY_TAKEN`
- `int NOT_REGISTERED`
- `int TOO_MANY_REGISTRATIONS`
- `Integer codeLength`
- `Long codeTimeLeft`
- `long codeTimestampExpires`
- `String hash`
- `Profile profile`
- `ProfileToken profileToken`
- `List<String> suggestedLogins`

#### auth/YandexResponse
- `int CODE_ALREADY_SEND`
- `int EMAIL_ALREADY_TAKEN`
- `int EMAIL_SERVICE_DISALLOWED`
- `int INVALID_EMAIL`
- `int INVALID_LOGIN`
- `int INVALID_REQUEST`
- `int LOGIN_ALREADY_TAKEN`
- `int NOT_REGISTERED`
- `int TOO_MANY_REGISTRATIONS`
- `Integer codeLength`
- `Long codeTimeLeft`
- `long codeTimestampExpires`
- `String email`
- `String hash`
- `Profile profile`
- `ProfileToken profileToken`
- `List<String> suggestedLogins`

#### bookmarks/BookmarksExportResponse
- `int INVALID_EXTRA_FIELDS`
- `int INVALID_PROFILE_LISTS`
- `List<Release> releases`

#### bookmarks/BookmarksImportResponse
- `int IMPORT_LIMIT_REACHED`

#### bookmarks/BookmarksImportStatusResponse
- `int IMPORT_LIMIT_REACHED`

#### channels/BlogCreateResponse
- `int REPUTATION_LEVEL_TOO_LOW`
- `Channel channel`

#### channels/ChannelBlockManageResponse
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_NOT_OWNED`
- `int INVALID_EXPIRE_DATE`
- `int INVALID_REASON`
- `int TARGET_PROFILE_NOT_FOUND`

#### channels/ChannelBlockResponse
- `int BLOCK_NOT_FOUND`
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_NOT_OWNED`
- `ChannelBlock channelBlock`

#### channels/ChannelCreateEditResponse
- `int CHANNEL_CREATOR_BANNED`
- `int CHANNEL_LIMIT_REACHED`
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_NOT_OWNED`
- `int INVALID_DESCRIPTION`
- `int INVALID_TITLE`
- `Channel channel`

#### channels/ChannelDeleteResponse
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_NOT_OWNED`

#### channels/ChannelPermissionManageResponse
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_NOT_OWNED`
- `int PERMISSION_INVALID`
- `int TARGET_PROFILE_NOT_FOUND`

#### channels/ChannelResponse
- `int CHANNEL_NOT_FOUND`
- `Channel channel`
- `long suggestionCount`

#### channels/ChannelSubscribeResponse
- `int SUBSCRIPTION_EXISTS`
- `int SUBSCRIPTION_LIMIT_REACHED`

#### channels/ChannelUnsubscribeResponse
- `int SUBSCRIPTION_NOT_EXISTS`

#### channels/ChannelUploadCoverAvatarResponse
- `int CHANNEL_NOT_FOUND`
- `int CHANNEL_NOT_OWNED`
- `String url`

#### collection/CollectionCreateEditResponse
- `int COLLECTION_DELETED`
- `int COLLECTION_LIMIT_REACHED`
- `int COLLECTION_NOT_FOUND`
- `int COLLECTION_NOT_OWNED`
- `int INVALID_DESCRIPTION`
- `int INVALID_RELEASES`
- `int INVALID_TITLE`
- `int RELEASE_LIMIT_REACHED`
- `Collection collection`

#### collection/CollectionDeleteResponse
- `int COLLECTION_DELETED`
- `int COLLECTION_NOT_FOUND`
- `int COLLECTION_NOT_OWNED`

#### collection/CollectionEditImageResponse
- `int COLLECTION_NOT_FOUND`
- `String url`

#### collection/CollectionResponse
- `int INVALID_ID`
- `int IS_DELETED`
- `int IS_PRIVATE`
- `Collection collection`
- `long completedCount`
- `long droppedCount`
- `long holdOnCount`
- `long planCount`
- `long watchingCount`

#### collection/FavoriteCollectionAddResponse
- `int COLLECTION_ALREADY_IN_FAVORITE`
- `int COLLECTION_NOT_FOUND`

#### collection/FavoriteCollectionDeleteResponse
- `int COLLECTION_NOT_FOUND`

#### collection/ReleaseAddCollectionResponse
- `int COLLECTION_DELETED`
- `int COLLECTION_NOT_FOUND`
- `int COLLECTION_NOT_OWNED`
- `int INVALID_RELEASE`
- `int RELEASE_ALREADY_IN_COLLECTION`
- `int RELEASE_LIMIT_REACHED`

#### comments/CommentAddResponse
- `int COMMENT_IS_TOO_LONG`
- `int COMMENT_IS_TOO_SHORT`
- `int COMMENT_LIMIT_REACHED`
- `int COMMENT_NOT_FOUND`
- `int EMBEDDABLE_NOT_FOUND`
- `int IN_BLOCKLIST`
- `int PROFILE_NOT_FOUND`
- `T comment`

#### comments/CommentDeleteResponse
- `int COMMENT_NOT_FOUND`
- `int COMMENT_NOT_OWNED`

#### comments/CommentEditResponse
- `int COMMENT_IS_TOO_LONG`
- `int COMMENT_IS_TOO_SHORT`
- `int COMMENT_NOT_FOUND`
- `int COMMENT_NOT_OWNED`
- `int COMMENT_WAS_DELETED`
- `int EMBEDDABLE_NOT_FOUND`

#### comments/CommentVoteResponse
- `int INSUFFICIENT_ACCOUNT_AGE`
- `int NEGATIVE_VOTE_LIMIT_REACHED`

#### common/TypeResponse
- `List<Long> popularTypeIds`
- `List<Type> types`
- `List<Type> list`
- `return list`
- `return null`

#### config/AnixPlayerConfigResponse
- `long lastVersionCode`
- `String whatsNew`
- `Map<String, String> downloadLinks`

#### config/ConfigUrlsResponse
- `LinkedHashSet<String> apiUrls`
- `boolean consentRequired`
- `String editorUrl`
- `boolean googleAuthAvailable`
- `boolean shouldUseMirrorUrls`
- `String staticDomain`
- `boolean telegramAuthAvailable`
- `boolean vkAuthAvailable`
- `boolean yandexAuthAvailable`

#### config/TogglesResponse
- `long adBannerDelay`
- `long adBannerSizeType`
- `long adInterstitialDelay`
- `String codecProfile`
- `boolean impMessageEnabled`
- `boolean inAppUpdates`
- `long inAppUpdatesFlexibleDelay`
- `boolean inAppUpdatesImmediate`
- `boolean kodikIframeAd`
- `int lastGPVersionCode`
- `int lastVersionCode`
- `int minBlogCreateRatingScore`
- `int minGPVersionCode`
- `int minVersionCode`
- `boolean overrideGPVersion`
- `boolean sibnetRandUserAgent`
- `boolean snowfall`
- `boolean sponsorshipAvailable`
- `boolean sponsorshipPromotion`
- `String whatsNew`
- `String downloadLink`
- `String gpWhatsNew`
- `String gpDownloadLink`
- `String impMessageText`
- `String impMessageBackgroundColor`
- `String impMessageTextColor`
- `String impMessageLink`
- `String adBannerBlockId`
- `String adInterstitialBlockId`
- `String kodikVideoLinksUrl`
- `String sibnetUserAgent`
- `String torlookUrl`
- `String baseUrl`
- `String iframeEmbedUrl`
- `String kodikAdIframeUrl`
- `String editorUrl`
- `String staticDomain`
- `String sponsorshipText`
- `String pageNoConnectionUrl`
- `String searchBarIconUrl`
- `boolean searchBarIconTint`
- `String searchBarIconAction`
- `String searchBarIconValue`
- `boolean googleAuthAvailable`
- `boolean telegramAuthAvailable`
- `boolean vkAuthAvailable`
- `boolean yandexAuthAvailable`
- `boolean consentRequired`

#### feed/SubscriptionCountResponse
- `int subscriptionCount`

#### notifications/NotificationCountResponse
- `long count`

#### preferences/NotificationPreferenceResponse
- `boolean isArticleNotificationsEnabled`
- `boolean isCommentNotificationsEnabled`
- `boolean isEpisodeNotificationsEnabled`
- `boolean isFirstEpisodeNotificationEnabled`
- `boolean isMyArticleCommentNotificationsEnabled`
- `boolean isMyCollectionCommentNotificationsEnabled`
- `boolean isRelatedReleaseNotificationsEnabled`
- `boolean isReleaseTypeNotificationsEnabled`
- `boolean isReportProcessNotificationsEnabled`
- `Set<ProfileStatusNotificationPreference> profileStatusNotificationPreferences`
- `Set<ProfileTypeNotificationPreference> profileTypeNotificationPreferences`
- `Set<ProfileStatusNotificationPreference> set`
- `return set`
- `return null`
- `Set<ProfileTypeNotificationPreference> set`
- `return set`
- `return null`

#### preferences/ProfileReleaseTypeNotificationPreferencesResponse
- `List<ProfileReleaseTypeNotificationPreference> profileReleaseTypeNotificationPreferences`
- `List<ProfileReleaseTypeNotificationPreference> list`
- `return list`
- `return null`

#### preferences/ProfileSelectPinnedSectionResponse
- `int INVALID_SECTION_ID`

#### preferences/ProfileSelectThemeResponse
- `int THEME_NOT_AVAILABLE`
- `int THEME_NOT_FOUND`
- `Theme theme`

#### profile/ChangeEmailConfirmResponse
- `int INVALID_PASSWORD`
- `String emailHint`

#### profile/ChangeEmailResendResponse
- `int CODE_CANNOT_SEND`
- `int INVALID_HASH`
- `int INVALID_OLD_EMAIL`
- `int INVALID_PASSWORD`
- `long timestampExpires`

#### profile/ChangeEmailResponse
- `int CODE_ALREADY_SEND`
- `int CODE_CANNOT_SEND`
- `int EMAIL_ALREADY_TAKEN`
- `int INVALID_EMAIL`
- `int INVALID_OLD_EMAIL`
- `int INVALID_PASSWORD`
- `String hash`
- `long timestampExpires`

#### profile/ChangeEmailVerifyResponse
- `int CODE_EXPIRED`
- `int CODE_INVALID`
- `int EMAIL_ALREADY_TAKEN`
- `int INVALID_EMAIL`
- `int INVALID_HASH`

#### profile/ChangeLoginInfoResponse
- `boolean isChangeAvailable`
- `long lastChangeAt`
- `long nextChangeAvailableAt`
- `String login`
- `String avatar`

#### profile/ChangeLoginResponse
- `int INVALID_LOGIN`
- `int LOGIN_ALREADY_TAKEN`
- `int TIME_LIMIT`
- `List<String> suggestedLogins`

#### profile/ChangePasswordResponse
- `int INVALID_CURRENT_PASSWORD`
- `int INVALID_PASSWORD`
- `String token`

#### profile/GoogleBindResponse
- `int GOOGLE_ALREADY_BOUND`
- `int INVALID_REQUEST`

#### profile/GoogleUnbindResponse
- `int GOOGLE_NOT_BOUND`

#### profile/ProfileDeletionResponse
- `int ALREADY_PROCESSED`
- `int ALREADY_REQUESTED`
- `int INVALID_PASSWORD`
- `int IN_PROGRESS`
- `int NOT_FOUND`
- `int UNKNOWN_ERROR`
- `long deleteAt`
- `long requestedAt`

#### profile/ProfileInfoResponse
- `Long channelId`
- `boolean isPermBanned`
- `boolean isSponsor`
- `long privilegeLevel`
- `int ratingScore`
- `long sponsorshipExpires`

#### profile/ProfilePreferenceResponse
- `Badge badge`
- `long banChangeAvatarExpires`
- `long banChangeLoginExpires`
- `Long channelId`
- `String emailHint`
- `boolean episodeChannelWidgetsHidden`
- `boolean isChangeAvatarBanned`
- `boolean isChangeLoginBanned`
- `boolean isGoogleBound`
- `boolean isIncognito`
- `boolean isLoginChanged`
- `boolean isTelegramBound`
- `boolean isVkBound`
- `boolean isYandexBound`
- `Integer pinnedSectionId`
- `int privacyCounts`
- `int privacyFriendRequests`
- `int privacySocial`
- `int privacyStats`
- `long selectedThemeId`
- `String avatar`
- `String status`
- `String vkPage`
- `String tgPage`
- `List<AvailableTheme> availableThemes`

#### profile/ProfileResponse
- `boolean isMyProfile`
- `Profile profile`

#### profile/ProfileSocialResponse
- `String vkPage`
- `String tgPage`
- `String instPage`
- `String ttPage`
- `String discordPage`

#### profile/RemoveFriendRequestResponse
- `int FRIENDSHIP_REMOVED`
- `int REQUEST_REMOVED`
- `Profile.FriendStatus friendStatus`

#### profile/SendFriendRequestResponse
- `int FRIEND_LIMIT_REACHED`
- `int FRIEND_REQUEST_LIMIT_REACHED`
- `int MY_PROFILE_WAS_BLOCKED`
- `int PROFILE_WAS_BLOCKED`
- `int REQUEST_CONFIRMED`
- `int REQUEST_SENT`
- `int TARGET_FRIEND_LIMIT_REACHED`
- `int TARGET_FRIEND_REQUESTS_DISALLOWED`
- `Profile.FriendStatus friendStatus`

#### profile/SocialEditResponse
- `int INVALID_DISCORD`
- `int INVALID_INST`
- `int INVALID_TG`
- `int INVALID_TT`
- `int INVALID_VK`

#### profile/TelegramBindResponse
- `int INVALID_REQUEST`
- `int TELEGRAM_ALREADY_BOUND`

#### profile/TelegramUnbindResponse
- `int TELEGRAM_NOT_BOUND`

#### profile/VkBindResponse
- `int INVALID_REQUEST`
- `int VK_ALREADY_BOUND`

#### profile/VkUnbindResponse
- `int VK_NOT_BOUND`

#### profile/YandexBindResponse
- `int INVALID_REQUEST`
- `int YANDEX_ALREADY_BOUND`

#### profile/YandexUnbindResponse
- `int YANDEX_NOT_BOUND`

#### profile/enforcement/ProfileEnforcementResponse
- `ProfileEnforcement enforcement`

#### profile/enforcement/ProfileHealthStatusResponse
- `long banCount`
- `long banFor3MonthCount`
- `long blogMuteExpires`
- `long blogSuspensionExpires`
- `long lastBanExpires`
- `long lastBanTimestamp`

#### release/ReleaseResponse
- `Release release`

#### release/episode/EpisodeResponse
- `List<Episode> episodes`

#### release/episode/EpisodeTargetResponse
- `Episode episode`

#### release/episode/SourcesResponse
- `List<Source> sources`

#### release/episode/TypeChannelResponse
- `boolean areWidgetsHiddenGlobally`
- `List<Article> articles`
- `Channel channel`
- `boolean isHiddenByUser`
- `boolean isWidgetEligible`

#### release/episode/TypesResponse
- `List<Type> types`

#### release/video/ReleaseVideosResponse
- `int INVALID_RELEASE_ID`
- `List<ReleaseVideoBlock> blocks`
- `boolean canAppeal`
- `List<? extends ReleaseVideo> lastVideos`
- `Release release`
- `List<ReleaseStreamingPlatform> streamingPlatforms`
- `EmptyList emptyList`

#### release/video/appeal/ReleaseVideoAppealResponse
- `int APPEAL_ALREADY_SENT`
- `int APPEAL_DISABLED`
- `int APPEAL_NOT_FOUND`
- `int APPEAL_NOT_OWNED`
- `int INVALID_CATEGORY`
- `int INVALID_RELEASE_ID`
- `int INVALID_TITLE`
- `int INVALID_URL`
- `int TOO_MANY_APPEALS`

#### release/video/appeal/ReleaseVideoCategoriesResponse
- `List<ReleaseVideoCategory> categories`

#### report/ReportResponse
- `int ENTITY_NOT_FOUND`
- `int INVALID_MESSAGE`
- `int REASON_NOT_FOUND`

#### search/FeedSearchResponse
- `PageableResponse<Article> articles`
- `PageableResponse<Channel> blogs`
- `PageableResponse<Channel> channels`
- `PageableResponse<String> tags`

#### search/ReleaseSearchResponse
- `Related related`
- `List<Release> releases`

---

## Приложение C. Перечисления и константы

- database.entity.notification.friend.ProfileFriendNotification :: Status: REQUEST, ACCEPT
- database.entity.preference.ProfileStatusNotificationPreference :: Status: FAVORITE_STATUS, STATUS_WATCHING, STATUS_PLAN, STATUS_COMPLETED, STATUS_HOLD_ON, STATUS_DROPPED
- database.entity.profile.Profile :: FriendStatus: PENDING_FIRST_SECOND, PENDING_SECOND_FIRST, FRIEND
- database.entity.profile.enforcement.ProfileEnforcement :: AppealStatus: UNKNOWN, NOT_SUBMITTED, SUBMITTED, ACCEPTED, REJECTED
- database.entity.profile.enforcement.ProfileEnforcement :: AppealType: UNKNOWN, NOT_AVAILABLE, MESSAGE, ADJUSTMENT
- database.entity.profile.enforcement.ProfileEnforcement :: EntityType: UNKNOWN, PROFILE, COLLECTION, CHANNEL, ARTICLE, ARTICLE_COMMENT, RELEASE_COMMENT, COLLECTION_COMMENT
- database.entity.profile.enforcement.ProfileEnforcement :: TargetEntityType: UNKNOWN, PROFILE, CHANNEL
- network.request.articles.ArticleEventRequest :: EntryPoint: UNKNOWN, ARTICLE, CHANNEL, FEED, LATEST, SEARCH
- network.request.articles.ArticleEventRequest :: Type: VIEW, OPEN, READ
- utils.ui.BadgeRarityEffect :: BadgeRarityEffect: EPIC, LEGENDARY
