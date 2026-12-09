# TOKSIM from the prebuilt release tarball: nothing is compiled.
#
#   nix-build nix/bin.nix --arg tarball ./dist/toksim-2.1.1-linux-x86_64.tar.gz
#   ./result/bin/toksim
#
# or install it into your profile:
#
#   nix-env -f nix/bin.nix --arg tarball ./dist/toksim-2.1.1-linux-x86_64.tar.gz -i
{ pkgs ? import <nixpkgs> { }
, tarball
}:

pkgs.stdenv.mkDerivation {
  pname = "toksim-bin";
  version = "2.1.1";
  src = tarball;

  nativeBuildInputs = [ pkgs.autoPatchelfHook pkgs.makeWrapper ];
  # the release binary links only libc and ALSA; Piper brings its own
  # libraries and needs the C++ runtime
  buildInputs = [ pkgs.alsa-lib pkgs.stdenv.cc.cc.lib ];

  dontConfigure = true;
  dontBuild = true;

  installPhase = ''
    runHook preInstall
    mkdir -p $out/lib/toksim $out/bin
    cp -r . $out/lib/toksim/
    runHook postInstall
  '';

  # winit and glutin open these with dlopen
  postFixup = ''
    makeWrapper $out/lib/toksim/toksim $out/bin/toksim \
      --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath (with pkgs; [
        libGL libxkbcommon wayland xorg.libX11 xorg.libXcursor xorg.libXi xorg.libXrandr alsa-lib
      ])} \
      --prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.espeak-ng ]}
    install -Dm644 $out/lib/toksim/toksim.desktop $out/share/applications/toksim.desktop 2>/dev/null || true
  '';

  meta = {
    description = "TOKSIM research site simulator (prebuilt release)";
    mainProgram = "toksim";
    platforms = [ "x86_64-linux" ];
  };
}
