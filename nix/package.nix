{
  lib,
  src,
  rustPlatform,
  pkg-config,
  wrapGAppsHook4,
  gtk4,
  libadwaita,
  mpv,
  sqlite,
}:

rustPlatform.buildRustPackage {
  pname = "anixart-gui";
  version = "0.1.0";
  inherit src;

  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [
    pkg-config
    wrapGAppsHook4
  ];
  buildInputs = [
    gtk4
    libadwaita
    mpv
    sqlite
  ];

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
