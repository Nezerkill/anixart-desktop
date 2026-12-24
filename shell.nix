# Nix dev-shell для проекта AnixArt Desktop.
# Использование: nix-shell --run "cargo build"
{ pkgs ? import <nixpkgs> {} }:

pkgs.mkShell {
  packages = with pkgs; [
    rustc
    cargo
    clippy
    rustfmt
    pkg-config
    gtk4
    libadwaita
    mpv
    ffmpeg-headless
  ];
  ANIXART_ANIME4K_DIR = "${pkgs.anime4k}";
}
