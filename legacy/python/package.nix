{ lib
, python3Packages
, qt6
}:

python3Packages.buildPythonApplication {
  pname = "toksim-python";
  version = "1.0.0";
  pyproject = true;

  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./pyproject.toml
      ./README.md
      ./toksim
      ./tests
    ];
  };

  build-system = [ python3Packages.setuptools ];

  dependencies = with python3Packages; [
    numpy
    pyside6
  ];

  nativeBuildInputs = [ qt6.wrapQtAppsHook ];

  buildInputs = [
    qt6.qtbase
    qt6.qtwayland
    qt6.qtmultimedia # audible alarm annunciator (QSoundEffect)
  ];

  # Qt wrapper arguments are passed to the Python wrapper instead of wrapping twice
  dontWrapQtApps = true;
  preFixup = ''
    makeWrapperArgs+=("''${qtWrapperArgs[@]}")
  '';

  nativeCheckInputs = [ python3Packages.pytestCheckHook ];

  preCheck = ''
    export HOME=$(mktemp -d)
    export QT_QPA_PLATFORM=offscreen
    export TOKSIM_AUDIO=beep
  '';

  pythonImportsCheck = [ "toksim" "toksim.engine" ];

  meta = {
    description = "TOKSIM 1.x (Python/Qt), superseded by the Rust TOKSIM 2";
    mainProgram = "toksim";
    platforms = lib.platforms.linux;
  };
}
