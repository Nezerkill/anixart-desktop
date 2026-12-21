{
  description = "AnixArt desktop client for Linux";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
    in
    {
      packages.${system}.default = pkgs.callPackage ./nix/package.nix { src = self; };

      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [
          rustc
          cargo
          clippy
          rustfmt
          pkg-config
          gtk4
          libadwaita
          mpv
          ffmpeg
          sqlite
        ];
      };

      formatter.${system} = pkgs.nixfmt;
    };
}
