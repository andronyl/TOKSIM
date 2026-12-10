{ lib
, rustPlatform
, fetchurl
, pkg-config
, makeWrapper
, alsa-lib
, libGL
, libxkbcommon
, wayland
, xorg
, piper-tts
, espeak-ng
  # plant announcer: Piper neural TTS with a bundled voice (about 63 MB).
  # Set to false for espeak-ng only, or override `voice` with another Piper model.
  # the full simulation test suite (about 5 minutes); `nix flake check` runs it
, runTests ? false
, withPiper ? true
, voice ? {
    model = fetchurl {
      url = "https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/en/en_GB/northern_english_male/medium/en_GB-northern_english_male-medium.onnx";
      hash = "sha256-V6IZro5jiHPbfRiJMwS+UGnEKGjzkruVw/8X8GkNBok=";
    };
    config = fetchurl {
      url = "https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/en/en_GB/northern_english_male/medium/en_GB-northern_english_male-medium.onnx.json";
      hash = "sha256-aVV+09l0RjRT6bDAndmaftDlK4uHtks1fb7rJUCpfUc=";
    };
    name = "en_GB-northern_english_male-medium";
  }
}:

let
  cargoToml = lib.importTOML ../Cargo.toml;

  # winit and glutin load these at run time with dlopen
  runtimeLibs = [
    libGL
    libxkbcommon
    wayland
    xorg.libX11
    xorg.libXcursor
    xorg.libXi
    xorg.libXrandr
    alsa-lib
  ];
in
rustPlatform.buildRustPackage {
  pname = "toksim";
  inherit (cargoToml.workspace.package) version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../scenarios
      ../share
      # embedded in the program (the manual) and read by its tests
      ../README.md
      ../README.ja.md
      ../packaging/toksim.example.toml
      ../docs/toksim.schema.json
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [ pkg-config makeWrapper ];
  buildInputs = [ alsa-lib ];

  # the simulation core's reference-band tests run the full physics model
  doCheck = runTests;
  checkType = "release";
  preCheck = ''
    export HOME=$(mktemp -d)
    export XDG_DATA_HOME=$HOME/.local/share
    export TOKSIM_AUDIO=off
  '';

  postInstall = ''
    install -Dm644 share/toksim.desktop $out/share/applications/toksim.desktop
    install -Dm644 share/toksim.svg $out/share/icons/hicolor/scalable/apps/toksim.svg
  '' + lib.optionalString withPiper ''
    install -Dm644 ${voice.model} $out/share/toksim/voices/${voice.name}.onnx
    install -Dm644 ${voice.config} $out/share/toksim/voices/${voice.name}.onnx.json
  '';

  postFixup = ''
    patchelf --add-rpath ${lib.makeLibraryPath runtimeLibs} $out/bin/toksim
    wrapProgram $out/bin/toksim \
      --prefix PATH : ${lib.makeBinPath [ espeak-ng ]} \
  '' + lib.optionalString withPiper ''
      --set-default TOKSIM_PIPER ${lib.getExe piper-tts} \
      --set-default TOKSIM_VOICE $out/share/toksim/voices/${voice.name}.onnx \
  '' + ''
      ;
  '';

  meta = {
    description = "Research site simulator (tokamak, hadron collider, small PWR, shared site utilities): control-room workstations, training scenarios, multi-station operation, plant announcer";
    mainProgram = "toksim";
    platforms = lib.platforms.linux;
  };
}
