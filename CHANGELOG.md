# Changelog

## 0.1.0

### Добавлено

- Workspace `anixart-api` + `anixart-cli`, Nix dev-shell (Rust 1.99, clippy, rustfmt).
- `ApiClient`: нормализация базового URL, `User-Agent` в формате мобильного клиента,
  токен как query-параметр, разбор HTTP/JSON-ошибок, form/JSON GET/POST, авторизованные варианты.
- Модели: конверты `Response`/`PageableResponse`, auth-DTO (`SignIn/SignUp/Verify/...`),
  доменные `Profile`, `ProfileToken`, `Release`, `Episode`, `Source`, `Type`,
  ответы каталога и профиля.
- Эндпоинты: `AuthApi`, `CatalogApi` (релиз, поиск, related, типы, config/urls), `ProfileApi`.
- `FileTokenStore` (файл с правами `0600`).
- CLI: `login`, `profile`, `release`, `search`, `logout`.
- 35 тестов (юнит + wiremock + реальные ответы API), clippy `-D warnings` без замечаний.
- Проверен живой ответ `config/urls` api-s.anixsekai.com; закреплён тестом.

### Исправлено по независимому ревью

- Ключи моделей приведены к фактическому API: `Release`, `Episode`, `Source`, `Type` используют реальный snake_case (`title_ru`, `is_watched`, `episodes_count`, …) с alias'ами.
- `EntityRef<T>`: поля `release`, `source`, `type` принимают и объект, и числовой id.
- `@id` у эпизодов, `null`-поля (`title_alt`, `profile_list_status`, `icon`, `workers`) обработаны.
- HTTP 200 с `code != 0` теперь даёт `ApiError::Api { code }`; ответы без поля `code` (config/urls) не затрагиваются.
- Таймауты клиента: connect/read 10 с.
- Права `0600` выставляются и для уже существующего файла токена.
- CLI: пароль через `ANIXART_PASSWORD` или stdin вместо аргумента.
- Добавлены тесты на полных живых ответах (`tests/fixtures`, `tests/live_payloads.rs`) и на доменные коды ошибок.
- По второму ревью: атомарная запись токена (временный файл + rename), `InvalidCode` для нецелого `code`, объект `ReleaseStatus` (поле `status`), `rating_score: f64`, анонимные `release`/`type/all`, пароль без эха (`rpassword`), явная ошибка без `HOME`.

## GUI (фаза 2, в работе)

- Крейт `apps/anixart-gui` на GTK4 + libadwaita: окно приложения, экран входа,
  `AppState`, мост tokio→GLib через `async_channel`; общий `default_token_path()`.
- `FilterApi` (`POST filter/{page}`) в `anixart-api`.
- Оболочка с сайдбаром (`NavigationSplitView`), домашняя сетка релизов, поиск с дебаунсом,
  страница релиза, настройки (тема, базовый URL, выход), асинхронная загрузка обложек.
- Конфиг `~/.config/anixart/config.json` (базовый URL) сохраняется между запусками.

## Эпизоды и плеер (фаза 3, в работе)

- `anixart-api`: `EpisodeApi` (типы, источники, эпизоды, target, watch/unwatch), `HistoryApi`,
  `post_authed`, модели `TypesResponse/SourcesResponse/EpisodeResponse/EpisodeTargetResponse`.
- Новый крейт `anixart-parsers`: трейт `Parser`, диспетчеризация по 11 семействам хостов,
  браузерный HTTP-помощник; реализованы все 11 парсеров (Kodik, Sibnet, AniLibria, MailRu,
  SovetRomantica, Myvi, Allvideo, StudioMir, OK, RuTube, VKVideo best-effort).
- GUI: секция эпизодов на странице релиза (тип → источник → эпизоды), запуск mpv с
  Referer/Cookie и сохранение прогресса (`episode/watch`, `history/add`).
- `anixart-api`: `FavoriteApi`, `ProfileListApi` (списки статусов).
- GUI: вкладка «Закладки» (история, избранное, 6 статусов) с пагинацией и переходом на релиз.
- GUI: вкладка «Профиль» (данные аккаунта из `profile/info`); профиль из ответа входа сохраняется в состоянии.
- GUI: дисковый кеш обложек (`~/.cache/anixart/images`), кнопки «В избранное» и «Смотрю» на странице релиза.
- `anixart-api`: `ReleaseCommentApi`, модели `ReleaseComment`, `ProfileCompact`, `CommentAddRequest/Response`.
- GUI: секция комментариев к релизу (список с пагинацией и отправка).
- `anixart-api`: `AuthApi::sign_in_with_google`/`sign_up_with_google`, модель `GoogleResponse`.
- GUI: вход через Google — OAuth 2.0 loopback + PKCE (`google_oauth.rs`), кнопка на экране входа;
  нужно задать `ANIXART_GOOGLE_CLIENT_ID` (OAuth-клиент типа «Desktop»).
- GUI: регистрация через Google при ответе `code=3` — форма логина/email (`sign_up_with_google`),
  затем подтверждение кода (`auth/verify`). `ApiError::Api` теперь несёт тело ответа (`hash`, `suggested_logins`).
- `anixart-api`: модель статей (`Article`, `ArticlePayload`, `ArticleBlock`) и `FeedApi`; помощники `text()`/`preview()`.
- GUI: вкладка «Лента» (моя лента / последнее) с пагинацией и карточками статей.
- GUI: ответы на комментарии (`parentCommentId`/`replyToProfileId`) и голоса за комментарии (👍/👎).
- GUI: встроенный libmpv-плеер (render API в `GtkGLArea`) на странице «Плеер», заменивший внешний mpv;
  пауза/стоп, отметка просмотра, демо-режим `ANIXART_DEMO_VIDEO` для проверки на реальном потоке.
- GUI-плеер: выбор качества из полученных потоков, перемотка (прогресс-бар + ±10 с), кнопка полноэкранного режима.
- iframe-эпизоды (Kodik и подобные): обновление ссылки через `episode/target` и открытие в браузере.
- `anixart-api`: `NotificationApi` и модели уведомлений (полиморфный `NotificationItem`, счётчик).
- GUI: вкладка «Уведомления» (список, «Прочитать все», переход к релизу) и фоновый опрос
  счётчика раз в минуту с системным уведомлением через `notify-send`.
- `anixart-api`: `CollectionApi`, `CollectionMyApi` и модели коллекций (создание/редактирование,
  удаление, добавление релизов, список релизов).
- GUI: вкладка «Коллекции», страница коллекции с релизами и диалог-редактор
  (название, описание, приватность, список ID релизов).
- `anixart-api`: типизированные блоки статей (`ArticleData`: paragraph/header/quote/list/media/embed/delimiter)
  и `ArticleApi` (чтение, голос).
- GUI: полноценная страница чтения статьи с рендером всех поддерживаемых блоков; статьи открываются из ленты.
- `anixart-api`: `ChannelApi` и модели каналов (список, страница, создание/редактирование, удаление).
- GUI: вкладка «Каналы» (список, создание), страница канала (редактирование, удаление) и диалог-редактор.
- `anixart-api`: multipart-загрузка аватара/обложки канала и удаление обложки (`ChannelApi`).
- GUI: кнопки «Аватар»/«Обложка» на странице канала с выбором файла (`GtkFileDialog`).
- Внешние ограничения: живой Google-вход требует OAuth-клиента пользователя
  (`ANIXART_GOOGLE_CLIENT_ID`).
