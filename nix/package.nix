{
  lib,
  src,
  rustPlatform,
  pkg-config,
  wrapGAppsHook4,
  makeDesktopItem,
  copyDesktopItems,
  librsvg,
  gtk4,
  libadwaita,
  mpv,
  xdg-utils,
  libnotify,
  ffmpeg-headless,
  matugen,
  anime4k,
}:

let
  filteredSrc = lib.fileset.toSource {
    root = src;
    fileset = lib.fileset.unions [
      (src + "/Cargo.toml")
      (src + "/Cargo.lock")
      (src + "/crates")
      (src + "/apps")
    ];
  };
in
rustPlatform.buildRustPackage {
  pname = "anixart-gui";
  version = "0.1.0";
  src = filteredSrc;

  cargoLock.lockFile = ../Cargo.lock;
  cargoBuildFlags = [
    "-p"
    "anixart-gui"
  ];
  cargoTestFlags = [ "--workspace" ];

  nativeBuildInputs = [
    pkg-config
    wrapGAppsHook4
    copyDesktopItems
    librsvg
  ];
  buildInputs = [
    gtk4
    libadwaita
    mpv
  ];

  desktopItems = [
    (makeDesktopItem {
      name = "com.swiftsoft.anixartd";
      desktopName = "AnixArt";
      genericName = "Anime Client";
      comment = "AnixArt desktop client (GTK4 + libmpv)";
      exec = "anixart-gui";
      icon = "com.swiftsoft.anixartd";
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
      startupWMClass = "com.swiftsoft.anixartd";
    })
  ];

  postInstall = ''
    icon_src=apps/anixart-gui/assets/com.swiftsoft.anixartd.desktop.svg
    install -Dm644 "$icon_src" \
      $out/share/icons/hicolor/scalable/apps/com.swiftsoft.anixartd.svg
    for size in 48 128 256; do
      mkdir -p "$out/share/icons/hicolor/''${size}x''${size}/apps"
      rsvg-convert -w "$size" -h "$size" "$icon_src" \
        -o "$out/share/icons/hicolor/''${size}x''${size}/apps/com.swiftsoft.anixartd.png"
    done
  '';

  preCheck = ''
    export HOME="$TMPDIR"
    export XDG_CONFIG_HOME="$TMPDIR/config"
    export XDG_CACHE_HOME="$TMPDIR/cache"
    export XDG_DATA_HOME="$TMPDIR/data"
  '';

  preFixup = ''
    gappsWrapperArgs+=(
      --set-default ANIXART_ANIME4K_DIR ${anime4k}
      --suffix PATH : ${
        lib.makeBinPath [
          xdg-utils
          libnotify
          ffmpeg-headless
          matugen
        ]
      }
    )
  '';

  meta = {
    description = "AnixArt desktop client (GTK4 + libmpv)";
    homepage = "https://github.com/Nezerkill/anixart-desktop";
    license = lib.licenses.gpl3Plus;
    mainProgram = "anixart-gui";
    platforms = [ "x86_64-linux" ];
  };
}
