{
  lib,
  src,
  rustPlatform,
  pkg-config,
  wrapGAppsHook4,
  makeDesktopItem,
  copyDesktopItems,
  gtk4,
  libadwaita,
  mpv,
  sqlite,
  xdg-utils,
  libnotify,
  ffmpeg,
}:

rustPlatform.buildRustPackage {
  pname = "anixart-gui";
  version = "0.1.0";
  inherit src;

  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [
    pkg-config
    wrapGAppsHook4
    copyDesktopItems
  ];
  buildInputs = [
    gtk4
    libadwaita
    mpv
    sqlite
  ];

  desktopItems = [
    (makeDesktopItem {
      name = "com.swiftsoft.anixartd.desktop";
      desktopName = "AnixArt";
      genericName = "Anime Client";
      comment = "AnixArt desktop client (GTK4 + libmpv)";
      exec = "anixart-gui";
      icon = "com.swiftsoft.anixartd.desktop";
      categories = [
        "AudioVideo"
        "Video"
        "Player"
        "GTK"
      ];
      keywords = [
        "anime"
        "anixart"
        "video"
        "player"
      ];
      startupWMClass = "com.swiftsoft.anixartd.desktop";
    })
  ];

  postInstall = ''
    install -Dm644 apps/anixart-gui/assets/com.swiftsoft.anixartd.desktop.svg \
      $out/share/icons/hicolor/scalable/apps/com.swiftsoft.anixartd.desktop.svg
  '';

  preFixup = ''
    gappsWrapperArgs+=(--suffix PATH : ${
      lib.makeBinPath [
        xdg-utils
        libnotify
        ffmpeg
      ]
    })
  '';

  # Юнит-тесты с GTK/mpv требуют графического окружения и в песочнице не нужны.
  doCheck = false;

  meta = {
    description = "AnixArt desktop client (GTK4 + libmpv)";
    homepage = "https://github.com/Nezerkill/anixart-desktop";
    license = lib.licenses.gpl3Plus;
    mainProgram = "anixart-gui";
    platforms = [ "x86_64-linux" ];
  };
}
