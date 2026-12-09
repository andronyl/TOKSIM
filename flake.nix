{
  description = "TOKSIM - research site simulator (tokamak, collider, SMR, site utilities)";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      overlays.default = final: _prev: {
        toksim = final.callPackage ./nix/package.nix { };
      };

      packages = forAllSystems (pkgs: rec {
        toksim = pkgs.callPackage ./nix/package.nix { };
        # without the bundled Piper voice (espeak-ng announcer only)
        toksim-lite = toksim.override { withPiper = false; };
        # the original Python/Qt implementation, kept for reference
        toksim-python = pkgs.callPackage ./legacy/python/package.nix { };
        default = toksim;
      });

      apps = forAllSystems (pkgs:
        let p = self.packages.${pkgs.stdenv.hostPlatform.system}; in {
          default = { type = "app"; program = "${p.toksim}/bin/toksim"; };
          toksim-python = { type = "app"; program = "${p.toksim-python}/bin/toksim"; };
        });

      devShells = forAllSystems (pkgs:
        let
          runtimeLibs = with pkgs; [ libGL libxkbcommon wayland xorg.libX11 xorg.libXcursor xorg.libXi xorg.libXrandr alsa-lib ];
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [ cargo rustc clippy rustfmt rust-analyzer pkg-config alsa-lib piper-tts espeak-ng ];
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
            shellHook = ''
              echo "toksim dev shell: cargo run --release -- gui | cargo test --release"
            '';
          };
          python = pkgs.mkShell {
            packages = [
              (pkgs.python3.withPackages (ps: [ ps.numpy ps.pyside6 ps.pytest ]))
              pkgs.qt6.qtbase
              pkgs.qt6.qtwayland
              pkgs.qt6.qtmultimedia
            ];
            shellHook = ''
              export QT_PLUGIN_PATH="${pkgs.qt6.qtbase}/${pkgs.qt6.qtbase.qtPluginPrefix}:${pkgs.qt6.qtwayland}/${pkgs.qt6.qtbase.qtPluginPrefix}:${pkgs.qt6.qtmultimedia}/${pkgs.qt6.qtbase.qtPluginPrefix}''${QT_PLUGIN_PATH:+:$QT_PLUGIN_PATH}"
              export PYTHONPATH="$PWD/legacy/python''${PYTHONPATH:+:$PYTHONPATH}"
            '';
          };
        });

      checks = forAllSystems (pkgs: {
        toksim = self.packages.${pkgs.stdenv.hostPlatform.system}.toksim.override { runTests = true; };
      });

      formatter = forAllSystems (pkgs: pkgs.nixpkgs-fmt);
    };
}
