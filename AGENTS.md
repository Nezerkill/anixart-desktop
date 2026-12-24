# AGENTS.md — AnixArt Desktop

Нативный Linux-клиент AnixArt (Rust 2021 workspace: `crates/{anixart-api,anixart-parsers}`, `apps/{anixart-cli,anixart-gui}`). Подробная архитектура — в `Agents/ARCHITECTURE.md`, спецификация API — в `Spec.md`.

## Сборка и проверки

На хосте `cargo` нет в базовом PATH — всегда запускать команды сборки/проверки на хосте через Nix dev-shell (`distrobox-host-exec` из Distrobox):

```bash
cd ~/Documents/anixart
nix develop --command cargo check --workspace --all-targets
nix develop --command cargo test --workspace
nix develop --command cargo clippy --workspace --all-targets -- -D warnings
nix build
```

## Интеграция с NixOS (`~/dotfiles`)

- Пакет подключён в `~/dotfiles/flake.nix` как input `anixart-desktop` (`github:Nezerkill/anixart-desktop`) и устанавливается в `~/dotfiles/home/programs/anixart.nix`.
- При обновлении `.desktop` (`com.swiftsoft.anixartd.desktop`), иконки или зависимостей проверять итоговый пакет через `nix build` и содержимое `./result/share/`.

## Неочевидные ограничения (грабли)

- **GTK4 + libmpv + Wayland/Hyprland:**
  - `APP_ID` приложения — `com.swiftsoft.anixartd` (десктоп-файл `com.swiftsoft.anixartd.desktop`).
  - В `main()` до запуска потоков и GTK вызываются `gtk_disable_setlocale()` + `setlocale(LC_ALL, "")` + `setlocale(LC_NUMERIC, "C")` (GTK меняет локаль, `libmpv` требует `LC_NUMERIC=C`, а `setlocale` небезопасна при активных потоках).
  - Рендерер GTK — `GSK_RENDERER=gl` для совместимости с `GtkGLArea` / `libmpv` на `amdgpu`.
  - Полноэкранные чёрные вспышки на Hyprland вызывались `render.direct_scanout = 1` на хосте (должно оставаться `2` / `auto`), а не багом в `mpv.rs` — при графических багах сначала проверять симптомы и настройки композитора.
  - Кеш GLSL-шейдеров апскейлинга лежит в `~/.cache/anixart/shaders/`, дисковый кеш скомпилированных шейдеров `libmpv` — в `~/.cache/anixart/mpv-shader-cache/`; официальные нейросетевые шейдеры **Anime4K v4** (`pkgs.anime4k`) прокидываются через `ANIXART_ANIME4K_DIR`.
- **WebP на NixOS:** в системе нет `webp-pixbuf-loader`, поэтому `gdk::Texture::from_bytes` молча фейлит WebP — декодировать изображения в Rust через крейт `image`.
- **Темы и DMS/`matugen`:** `~/.config/gtk-4.0/gtk.css` (из DMS/matugen) загружается с приоритетом `USER (800)` и перебивает светлую/встроенные темы — стилевые провайдеры приложения должны использовать приоритет `STYLE_PROVIDER_PRIORITY_USER + 1`.
- **Особенности API AnixArt:**
  - Сервер может возвращать `null` в строковых полях — использовать `de_default` / `Option` в serde-моделях.
  - Коды голосования в комментариях: `0 = снять`, `1 = дизлайк`, `2 = лайк`.
  - В текстах встречаются HTML-сущности; ключи JSON смешанные (`snake_case` + `camelCase` с `rename`/`alias`); ссылочные поля разбираются через `EntityRef<T>`.
- **Хоткеи:** буквенные горячие клавиши плеера/UI дублировать на русскую раскладку (`I`/`Ш`, `P`/`З`, `U`/`Г` и т.д.).
