<!-- TOKSIM user manual: the one source of README.md and README.ja.md.
     Edit both languages of a section together, then run tools/manual.py. -->
<!-- section -->
<!-- en -->
# TOKSIM 2

Simulator of a research site on Sado Island, Japan, built as the site's own
control-room software rather than a game. Four machines and the plant they
share make one facility, and the island around it is part of the simulation:

- **LSC-1**, a large superconducting tokamak (fusion power plant prototype)
- **HCR-18**, an 18 km superconducting hadron collider with four experiments
- **SBR-1**, a small boiling water reactor (180 MWt / 56 MWe), which is also
  the **site power station**
- **SRR-1**, a 2 MW pool-type research reactor that pulses to over a gigawatt
- **HSN-1**, a pulsed spallation neutron source fed by the collider's injector
- the **site utilities**: the 154 kV / 33 kV site network with a flywheel
  motor-generator and island operation on SBR-1, the central helium cryoplant,
  the tritium facility, medical isotope production, cooling towers, fire
  services, flooding, environmental monitoring with a plume model, and the
  emergency control centre
- the **island**: its real coastline, terrain, towns, roads and ports; Sado's
  climate with winter monsoon snow and typhoons; JMA seismic intensities and
  tsunami warnings; and an off-site emergency response with evacuation by
  road and ferry

Each facility has an ISA-101 grey process HMI (with Japanese mimic conventions
where Japanese practice differs) with protection systems, alarms, event
reports, a historian and an instructor station, plus a plant soundscape and a
PA announcer. Every display, alarm, procedure, scenario and report is
available in English and Japanese, switchable at any time. The site is
persistent; several workstations can share it over the network; training
exercises and scored scenarios come with it, and every run can be replayed in
an after-action review.

All organisations in the simulator are fictional or generic ("the prefectural
government", "the national nuclear regulator", the broadcaster "TSB Tokisora
Broadcasting"); plant names are invented.

![Site overview](docs/screenshots/site.png)

<!-- ja -->
# TOKSIM 2

新潟県佐渡島にある研究サイトのシミュレータです。ゲームではなく、サイト自身の制御室ソフトウェアとして作られています。4つの装置とそれらが共有するプラントが一つの施設をなし、周囲の島もシミュレーションの一部です。

- **LSC-1**：大型超伝導トカマク（核融合発電プラント原型炉）
- **HCR-18**：4つの実験を持つ周長 18 km の超伝導ハドロン加速器
- **SBR-1**：小型沸騰水型原子炉（熱出力 180 MW／電気出力 56 MW）。サイトの**発電所**も兼ねる
- **SRR-1**：ギガワットを超えるパルス運転ができる 2 MW のプール型研究炉
- **HSN-1**：加速器の入射器から供給されるパルス核破砕中性子源
- **所内ユーティリティ**：フライホイール電動発電機と SBR-1 によるアイランド運転を備えた 154 kV／33 kV 所内電気網、中央ヘリウム冷凍設備、トリチウム施設、医療用同位体製造、冷却塔、消防、浸水対策、プルームモデル付き環境監視、緊急時対策所
- **島**：実際の海岸線、地形、町、道路、港。冬の季節風による積雪や台風を含む佐渡の気候。気象庁震度と津波警報。道路とフェリーによる避難を含む敷地外の緊急時対応

各施設には ISA-101 準拠のグレー基調のプロセス HMI（日本の慣行が異なる部分は日本式の系統図表記）があり、保護系、警報、イベント報告書、ヒストリアン、教官卓、プラントの音環境、所内放送を備えます。すべての表示、警報、手順、シナリオ、報告書は英語と日本語で使え、いつでも切り替えられます。サイトの状態は保存され、複数の端末でネットワーク越しに共有でき、訓練演習と採点付きシナリオが付属し、すべての実行を事後検証で再生できます。

シミュレータに登場する組織はすべて架空または一般名称です（「県庁」「原子力規制当局」、放送局「ときそら放送 TSB」など）。プラント名も架空です。

![サイト概要](docs/screenshots/ja/site.png)

<!-- section -->
<!-- en -->
## Download and run (no install)

Standalone builds include the Piper speech engine with two British English
voices (the plant announcer and the broadcaster's newsreader), the Noto Sans JP
font for Japanese text, and the manual in both languages (`MANUAL.md`,
`MANUAL.ja.md`):

- **Linux** (x86_64, glibc 2.28 or newer): `toksim-2.3.0-linux-x86_64.tar.gz`,
  unpack and run `./toksim`, or the single-file
  `toksim-2.3.0-linux-x86_64.AppImage`
- **Windows** (x86_64): `toksim-2.3.0-windows-x86_64.zip`, unpack and run
  `toksim.exe`, or install `toksim-2.3.0-windows-x86_64.msi`
- **macOS**: `toksim-2.3.0-macos-<arch>.tar.gz` from the GitHub release

Every release lists SHA-256 checksums, a software bill of materials and signed
build provenance; see SECURITY.md for how to verify a download.

They are built by `packaging/make-release.sh` into `dist/`. Data lives in
`~/.local/share/toksim` (Linux) or `%APPDATA%\toksim` (Windows); set
`TOKSIM_DATA` to keep it elsewhere, for example on a USB stick.

Started without arguments, TOKSIM opens the **main menu**: continue the site,
start a fresh site, training and scenarios, host or join a multiplayer session,
settings (language, interface scale, day/night/high-contrast theme,
colour-blind-safe colours, point-and-call prompts, volumes, announcer mode,
start speed, tokamak configuration, operator name, team, desk and role) and
quit.
MAIN MENU in the status bar saves the site and returns there.

![Main menu](docs/screenshots/menu.png)

<!-- ja -->
## ダウンロードと実行（インストール不要）

単体配布版には、音声合成エンジン Piper と英国英語の音声2種（プラント放送と放送局のニュース読み上げ）、日本語表示用の Noto Sans JP フォント、両言語のマニュアル（`MANUAL.md`、`MANUAL.ja.md`）が含まれます：

- **Linux**（x86_64、glibc 2.28 以降）：`toksim-2.3.0-linux-x86_64.tar.gz` を展開して `./toksim` を実行、または1ファイルの `toksim-2.3.0-linux-x86_64.AppImage`
- **Windows**（x86_64）：`toksim-2.3.0-windows-x86_64.zip` を展開して `toksim.exe` を実行、またはインストーラ `toksim-2.3.0-windows-x86_64.msi`
- **macOS**：GitHub のリリースにある `toksim-2.3.0-macos-<arch>.tar.gz`

各リリースには SHA-256 チェックサム、ソフトウェア部品表（SBOM）、署名付きのビルド来歴が付きます。ダウンロードの検証方法は SECURITY.md を参照してください。

これらは `packaging/make-release.sh` で `dist/` に作られます。データは `~/.local/share/toksim`（Linux）または `%APPDATA%\toksim`（Windows）に置かれます。USB メモリなど別の場所に置くには `TOKSIM_DATA` を設定してください。

引数なしで起動すると**メインメニュー**が開きます：サイトを続ける、新しいサイトを始める、訓練とシナリオ、マルチプレイのホストまたは参加、設定（言語、画面の拡大率、昼／夜／高コントラストのテーマ、色覚多様性に配慮した配色、指差呼称の確認、音量、放送モード、開始時の速度、トカマク構成、運転員名、チーム、卓、役割）、終了。ステータスバーの「メインメニュー」でサイトを保存してメニューに戻ります。

![メインメニュー](docs/screenshots/ja/menu.png)

<!-- section -->
<!-- en -->
## Command line

```
toksim                               main menu
toksim gui [SCENARIO] [--fresh]      workstation straight away; SCENARIO picks the tokamak plant
         [--desk D] [--role R] [--name N] [--team T]
toksim gui --host [--port P] [--password W]
                                     workstation that also serves the site to others
toksim join HOST[:PORT] --desk D --name N [--role R] [--team T] [--password W]
                                     workstation joining a hosted site
toksim server [SCENARIO] [--port P] [--password W]
                                     headless site server (autosaves, logs to stdout)
toksim run SCENARIO [options]        headless tokamak pulse(s): summary table, event reports, CSV
toksim list                          built-in tokamak scenarios
toksim show SCENARIO                 fully resolved scenario as TOML (start a new one from this)
toksim malfunctions                  instructor malfunction catalogue (all facilities)
toksim audio-check [--out F.wav]     audio system check: renders signals, ambience, PA test call
```

Desks: `supervisor` (everything, including the ECC and the off-site
response), `tokamak`, `collider`, `experiments`, `smr` (SBR-1), `rr` (SRR-1),
`utilities`, `instructor`. Roles: `operator`, `supervisor`, `engineer`, `instructor`.
Built-in tokamak scenarios: `large-sc-tokamak` (LSC-1, default), `compact-hts`
(CHF-1), `demo-class` (DPP-1), `pilot-plant-hts` (PPH-1). Any `.toml` path
works too.

<!-- ja -->
## コマンドライン

```
toksim                               main menu
toksim gui [SCENARIO] [--fresh]      workstation straight away; SCENARIO picks the tokamak plant
         [--desk D] [--role R] [--name N] [--team T]
toksim gui --host [--port P] [--password W]
                                     workstation that also serves the site to others
toksim join HOST[:PORT] --desk D --name N [--role R] [--team T] [--password W]
                                     workstation joining a hosted site
toksim server [SCENARIO] [--port P] [--password W]
                                     headless site server (autosaves, logs to stdout)
toksim run SCENARIO [options]        headless tokamak pulse(s): summary table, event reports, CSV
toksim list                          built-in tokamak scenarios
toksim show SCENARIO                 fully resolved scenario as TOML (start a new one from this)
toksim malfunctions                  instructor malfunction catalogue (all facilities)
toksim audio-check [--out F.wav]     audio system check: renders signals, ambience, PA test call
```

卓：`supervisor`（当直長：緊急時対策所と敷地外対応を含むすべて）、`tokamak`、`collider`、`experiments`、`smr`（SBR-1）、`rr`（SRR-1）、`utilities`、`instructor`。役割：`operator`、`supervisor`、`engineer`、`instructor`。内蔵のトカマク構成：`large-sc-tokamak`（LSC-1、既定）、`compact-hts`（CHF-1）、`demo-class`（DPP-1）、`pilot-plant-hts`（PPH-1）。任意の `.toml` ファイルも指定できます。

<!-- section -->
<!-- en -->
## Install on NixOS

```bash
nix run .                       # from a checkout
nix run .#toksim-lite           # without the bundled Piper voice (espeak-ng announcer)
nix run .#toksim-python         # the original Python/Qt version (legacy/python)
```

`nix run .` compiles TOKSIM's own Rust code once (a few minutes); everything
else comes from the NixOS binary cache. The test suite is not run unless you
ask for it (`nix flake check`). Run `nix flake lock` once so the flake stays on
one nixpkgs revision; adding `--override-input nixpkgs nixpkgs` instead reuses
your system's nixpkgs, so nothing is downloaded twice.

**Without compiling anything**, wrap the prebuilt release tarball (about 30
seconds, all downloads from the cache):

```bash
nix-build nix/bin.nix --arg tarball ./toksim-2.3.0-linux-x86_64.tar.gz
./result/bin/toksim
# or keep it installed:
nix-env -f nix/bin.nix --arg tarball ./toksim-2.3.0-linux-x86_64.tar.gz -i
```

Through the overlay, in a system or Home Manager configuration:

```nix
# flake.nix
inputs.toksim.url = "path:/home/you/src/toksim";      # or a git URL

# configuration.nix / home.nix
nixpkgs.overlays = [ inputs.toksim.overlays.default ];
environment.systemPackages = [ pkgs.toksim ];          # or home.packages
```

The package wraps `toksim` with Piper (`piper-tts`) and a British English voice
(`en_GB-northern_english_male-medium`, CC BY-SA 4.0, fetched from the
rhasspy/piper-voices release; the newsreader uses `en_GB-cori-medium`, public domain, when
it is installed next to it), puts
espeak-ng on the path as a fallback, and installs a desktop entry and icon. It
needs a working OpenGL driver (`hardware.graphics.enable = true`, the NixOS
default on desktops) and runs on Wayland or X11. Sound goes to the default
ALSA device; PipeWire and PulseAudio provide one.

Use a different voice by overriding the package:

```nix
pkgs.toksim.override {
  voice = { name = "en_US-ryan-high"; model = fetchurl { ... }; config = fetchurl { ... }; };
}
```

or at run time: `TOKSIM_VOICE=/path/to/voice.onnx toksim`. Without Nix, put
any Piper `.onnx` voice (with its `.onnx.json`) in `~/.local/share/toksim/voices/`
and `piper` on the `PATH`.

Development shell (Rust toolchain, ALSA, Piper, espeak-ng, GL libraries):

```bash
nix develop
cargo run --release -- gui
cargo test --release
```

<!-- ja -->
## NixOS へのインストール

```bash
nix run .                       # from a checkout
nix run .#toksim-lite           # without the bundled Piper voice (espeak-ng announcer)
nix run .#toksim-python         # the original Python/Qt version (legacy/python)
```

`nix run .` は TOKSIM 自身の Rust コードを一度だけコンパイルします（数分）。それ以外はすべて NixOS のバイナリキャッシュから取得します。テストは要求したとき（`nix flake check`）だけ実行されます。flake が一つの nixpkgs リビジョンに固定されるよう、一度 `nix flake lock` を実行してください。代わりに `--override-input nixpkgs nixpkgs` を付けるとシステムの nixpkgs を再利用し、二重にダウンロードしません。

**何もコンパイルせずに**、ビルド済みのリリース tar アーカイブをラップすることもできます（約30秒、ダウンロードはすべてキャッシュから）：

```bash
nix-build nix/bin.nix --arg tarball ./toksim-2.3.0-linux-x86_64.tar.gz
./result/bin/toksim
# or keep it installed:
nix-env -f nix/bin.nix --arg tarball ./toksim-2.3.0-linux-x86_64.tar.gz -i
```

システム構成または Home Manager の構成では overlay を使います：

```nix
# flake.nix
inputs.toksim.url = "path:/home/you/src/toksim";      # or a git URL

# configuration.nix / home.nix
nixpkgs.overlays = [ inputs.toksim.overlays.default ];
environment.systemPackages = [ pkgs.toksim ];          # or home.packages
```

パッケージは `toksim` を Piper（`piper-tts`）と英国英語の音声（`en_GB-northern_english_male-medium`、CC BY-SA 4.0、rhasspy/piper-voices のリリースから取得。ニュース読み上げは隣に `en_GB-cori-medium`（パブリックドメイン） があればそれを使う）でラップし、予備として espeak-ng をパスに置き、デスクトップエントリとアイコンをインストールします。動作する OpenGL ドライバ（`hardware.graphics.enable = true`、デスクトップでの NixOS の既定）が必要で、Wayland と X11 で動きます。音声は既定の ALSA デバイスへ出力されます。PipeWire と PulseAudio がこれを提供します。

別の音声を使うにはパッケージをオーバーライドします：

```nix
pkgs.toksim.override {
  voice = { name = "en_US-ryan-high"; model = fetchurl { ... }; config = fetchurl { ... }; };
}
```

または実行時に `TOKSIM_VOICE=/path/to/voice.onnx toksim`。Nix を使わない場合は、Piper の `.onnx` 音声（`.onnx.json` とともに）を `~/.local/share/toksim/voices/` に置き、`piper` をパスに置いてください。

開発用シェル（Rust ツールチェーン、ALSA、Piper、espeak-ng、GL ライブラリ）：

```bash
nix develop
cargo run --release -- gui
cargo test --release
```

<!-- section -->
<!-- en -->
## Several workstations (multiplayer)

One machine runs the site; the others join it. Every station sees the whole
site live. Commands run on the host under the identity of the station that
issued them, so the desks decide who may do what: the SBR-1 desk can scram the
reactor, the experiments desk can only run its detectors, the shift supervisor
can do everything.

```bash
# on the machine that runs the site (a workstation, or headless)
toksim gui --host --password tmi
toksim server --password tmi

# on the other machines
toksim join 192.168.1.20 --desk smr --name alice --password tmi
toksim join 192.168.1.20 --desk rr --name erin --password tmi
toksim join 192.168.1.20 --desk collider --name bob --password tmi
toksim join 192.168.1.20 --desk experiments --name carol --password tmi
toksim join 192.168.1.20 --desk instructor --role instructor --name dave --password tmi
```

The default port is 47031 (TCP). On NixOS, open it on the host:
`networking.firewall.allowedTCPPorts = [ 47031 ];`. The password never crosses
the network (stations prove they know it), but the traffic itself is not
encrypted: use it on a local network, or over a VPN or SSH tunnel. A station
that loses its connection keeps trying, shows *reconnecting*, and comes back in
step with the host; commands given meanwhile are refused, never queued. All
stations must run the same minor version (2.3 talks to 2.3).

Give each station a team with `--team` (or in the menu): the roster shows the
teams and the intercom can address your own team only. The stations share an
intercom (to all desks, one desk or your team), and the shift
supervisor can make typed site PA announcements, which the announcer reads out
on every station. Each station hears its own facility at full level and the
others through the walls. Hosting can also be started from the INTERCOM /
STATIONS display. Simulator controls (speed, freeze, initial conditions,
malfunctions) need a station joined with `--role instructor`.

The collider is built for teamwork. Before every fill the experiments must put
their detectors in a safe state and answer the injection handshake (the beam
interlock refuses injection otherwise). Detector high voltage goes on only in
STABLE BEAMS. An experiment's AUTO shifter does this when nobody is at its desk.

<!-- ja -->
## 複数の端末（マルチプレイ）

1台のマシンがサイトを運転し、他のマシンが参加します。すべての端末がサイト全体をリアルタイムで見られます。操作は発行した端末の身元でホスト上で実行されるため、誰が何をできるかは卓で決まります：SBR-1 卓は原子炉をスクラムでき、実験卓は自分の検出器しか操作できず、当直長はすべてを操作できます。

```bash
# on the machine that runs the site (a workstation, or headless)
toksim gui --host --password tmi
toksim server --password tmi

# on the other machines
toksim join 192.168.1.20 --desk smr --name alice --password tmi
toksim join 192.168.1.20 --desk rr --name erin --password tmi
toksim join 192.168.1.20 --desk collider --name bob --password tmi
toksim join 192.168.1.20 --desk experiments --name carol --password tmi
toksim join 192.168.1.20 --desk instructor --role instructor --name dave --password tmi
```

既定のポートは 47031（TCP）です。NixOS ではホスト側で開けてください：`networking.firewall.allowedTCPPorts = [ 47031 ];`。パスワード自体はネットワークに流れません（端末はパスワードを知っていることを証明します）が、通信は暗号化されません：ローカルネットワーク、または VPN や SSH トンネル越しに使ってください。接続が切れた端末は再接続を続けて「再接続中」と表示し、ホストと同期した状態に戻ります。その間のコマンドは拒否され、後から送られることはありません。全端末を同じマイナーバージョン（2.3 同士）にしてください。

各端末には `--team`（またはメニュー）でチームを設定できます：名簿にチームが表示され、インターホンで自分のチームだけに話しかけられます。端末間でインターホン（全卓、特定の卓、自分のチーム）を共有し、当直長は文字で所内放送ができ、各端末の放送装置がそれを読み上げます。各端末では自分の施設の音が最大音量で聞こえ、他の施設は壁越しに聞こえます。ホストはインターホン／端末表示からも開始できます。シミュレータの操作（速度、凍結、初期条件、故障）には `--role instructor` で参加した端末が必要です。

加速器はチームワーク向けに作られています。毎回のフィルの前に、各実験は検出器を安全状態にして入射ハンドシェイクに応答しなければなりません（そうでなければビームインターロックが入射を拒否します）。検出器の高電圧は安定ビーム中にのみ投入します。卓に誰もいないときは実験の自動当番がこれを行います。

<!-- section -->
<!-- en -->
## Hosting a site server

`toksim server` runs the site without a window for a training centre or a
long-running exercise. It reads `toksim.toml` from the data directory (or
`--config <file>`); every key is optional, the annotated defaults are in
`packaging/toksim.example.toml`, and environment variables override the file
(`TOKSIM_SERVER_PORT=47100`, `TOKSIM_SERVER_PASSWORD_FILE=/run/secrets/pw`).

```bash
toksim config check          # validate the file and the environment
toksim config show           # the effective configuration (password hidden)
toksim server                # run; Ctrl+C or SIGTERM saves and stops
toksim health 127.0.0.1:47032
```

The server answers `GET /health` (status, stations, plant time, real-time
factor, age of the last save) and `GET /ready` on port 47032 (localhost by
default) for monitoring. It saves every two minutes and on shutdown, and logs
to the terminal and to daily files in the data directory's `logs/` (14 days
kept; `--log-level debug` or `TOKSIM_LOG=debug` for more detail). Ready-made
deployments: `packaging/systemd/toksim.service` (Linux), `toksim service
install` (a Windows service) and the `Dockerfile` with
`packaging/docker-compose.yml` (a container with a health check).

<!-- ja -->
## サイトサーバーのホスト

`toksim server` はウィンドウなしでサイトを運転します。訓練センターや長時間の演習向けです。データディレクトリの `toksim.toml`（または `--config <ファイル>`）を読みます。すべての項目は省略でき、注釈付きの既定値は `packaging/toksim.example.toml` にあります。環境変数はファイルより優先されます（`TOKSIM_SERVER_PORT=47100`、`TOKSIM_SERVER_PASSWORD_FILE=/run/secrets/pw`）。

```bash
toksim config check          # validate the file and the environment
toksim config show           # the effective configuration (password hidden)
toksim server                # run; Ctrl+C or SIGTERM saves and stops
toksim health 127.0.0.1:47032
```

サーバーは監視用にポート 47032（既定ではローカルホストのみ）で `GET /health`（状態、端末数、プラント時刻、実時間比、最後の保存からの経過時間）と `GET /ready` に応答します。2分ごとと停止時に保存し、端末画面とデータディレクトリの `logs/` にある日ごとのファイル（14日分保持）にログを残します（詳しく見るには `--log-level debug` または `TOKSIM_LOG=debug`）。用意済みの配置：`packaging/systemd/toksim.service`（Linux）、`toksim service install`（Windows サービス）、`Dockerfile` と `packaging/docker-compose.yml`（ヘルスチェック付きのコンテナ）。

<!-- section -->
<!-- en -->
## Sado Island

The site stands on the west coast of Kosado, the southern lobe of Sado Island
in the Sea of Japan, at 12 m above sea level behind a 15 m seawall. The map
data (coastline, trunk to tertiary roads, towns, ports, the ferry routes from
Ryotsu and Ogi) come from OpenStreetMap (© OpenStreetMap contributors, ODbL)
and the terrain from a 200 m elevation model; `tools/build_sado_geo.py`
rebuilds them.

- **Time.** The plant clock shows Japan Standard Time; dates are written
  2031年1月14日 in Japanese and 2031-01-14 in English.
- **Climate.** Monthly normals for Sado; the winter monsoon brings north-
  westerly gales, snow on the ground and salt spray on the insulators
  (flashovers on the 154 kV line); summer typhoons; the wave height in the
  strait decides whether the ferries sail.
- **Earthquakes and tsunamis.** Ground motion is reported in JMA seismic
  intensity (shindo 0 to 7); SBR-1 and SRR-1 trip at 80 gal. Tsunamis come
  with advisories, warnings and major warnings, arrive after a delay, flood
  the coastal roads and can overtop the seawall.
- **Electricity** is 50 Hz, as in eastern Japan.

<!-- ja -->
## 佐渡島

サイトは日本海に浮かぶ佐渡島の南部、小佐渡の西海岸にあり、海抜 12 m、高さ 15 m の防潮堤の内側に建っています。地図データ（海岸線、幹線から三級までの道路、町、港、両津と小木からのフェリー航路）は OpenStreetMap（© OpenStreetMap contributors、ODbL）から、地形は 200 m 格子の標高モデルから取っています。`tools/build_sado_geo.py` で再生成できます。

- **時刻。** プラントの時計は日本標準時（JST）。日付は日本語では 2031年1月14日、英語では 2031-01-14 と表記します。
- **気候。** 佐渡の月別平年値。冬の季節風は北西の強風、積雪、碍子への塩分付着（154 kV 送電線のフラッシオーバ）をもたらし、夏には台風が来ます。海峡の波高でフェリーの運航可否が決まります。
- **地震と津波。** 地震動は気象庁震度（0～7）で報告されます。SBR-1 と SRR-1 は 80 ガルでトリップします。津波には津波注意報、津波警報、大津波警報があり、遅れて到達し、沿岸道路を冠水させ、防潮堤を越えることもあります。
- **電力**は東日本と同じ 50 Hz です。

<!-- section -->
<!-- en -->
## The site

![SBR-1 plant mimic](docs/screenshots/sbr_mimic.png)

**SBR-1 (180 MWt / 56 MWe boiling water reactor).** Six-group point kinetics
with void, Doppler, xenon and samarium feedback; a two-node vessel (liquid and
dome steam) with flashing and condensation; recirculation pumps with jet pumps,
separators and dryers; the **power-flow map** with rod lines, natural
circulation and the **instability exclusion region**, where density-wave
oscillations grow until the **OPRM** trips the reactor; thermal limits MCPR,
LHGR and MAPLHGR. Nuclear instrumentation from source to power range (SRM,
IRM with range switching, APRM, LPRM), the rod worth minimiser and the rod
sequence control system, scram accumulators, CRD hydraulics, alternate rod
insertion and standby liquid control. A mode switch with its interlocks;
three-element feedwater control; MSIVs, turbine bypass, six SRVs (three on
ADS). ECCS: RCIC, HPCF, core spray and RHR (LPCI, shutdown cooling, pool
cooling, sprays). A pressure-suppression containment: drywell and wetwell with
a nitrogen-inerted suppression pool, vacuum breakers, the heat capacity
temperature limit and filtered venting through the wetwell. A realistic
startup from cold shutdown to the grid.

**Severe accidents and SAMG.** Core uncovery, heat-up, zirconium oxidation and
hydrogen, melt, relocation, vessel failure and core-concrete interaction;
hydrogen in the drywell, wetwell and reactor building (recombiners, burns, a
building explosion); a source term to the environment with an INES estimate.
The SAMG display tracks SAG-1 to SAG-6 and SCG-1; fire engines and power
supply trucks come from the emergency equipment yard on high ground and
connect to the vessel, the drywell spray and the division I bus.

27 SBR-1 malfunctions include recirculation pump trips into the instability
region, MSIV closure with failure to scram, loss of feedwater with RCIC
trips, a stuck-open SRV, LOCAs, station blackout and SLC failure.

![SBR-1 reactor: power-flow map and rods](docs/screenshots/sbr_reactor.png)

![SRR-1 research reactor](docs/screenshots/rr.png)

**SRR-1 (2 MW pool-type research reactor).** Uranium-zirconium-hydride fuel
with a strong prompt temperature coefficient. Steady state up to 2 MW under an
automatic power controller on the regulating rod, and **pulse mode**: the
transient rod is fired out by compressed air from below 1 kW, the power rises
on a millisecond period to over a gigawatt and the fuel temperature turns it
round (a $2.00 pulse peaks at about 1.2 GW with an 11 ms width). Pool cooling
with a primary pump, heat exchanger and N-16 diffuser; four beam ports with
shutters and beam-area interlocks; irradiation positions for I-131 and Sm-153
targets that go to the isotope laboratory; a pneumatic rabbit for activation
analysis. Eleven malfunctions (a pool liner leak, pump and diffuser trips, a
stuck transient rod or shutter, a fuel element failure, loss of supply).

![HCR-18 ring overview](docs/screenshots/collider.png)

**HCR-18 (18 km, 0.45 to 4.7 TeV per beam).** Beam modes from injection
through ramp, squeeze and adjust to STABLE BEAMS, beam dump and ramp down;
filling schemes; luminosity from the beam parameters with burn-off, emittance
growth and levelling; pile-up. Eight sectors with powering, 1.9 K
cryogenics, quench protection, energy extraction and interconnect splices.
Machine protection: a beam interlock system with maskable inputs, beam loss
monitors with settable thresholds, UFO loss spikes, orbit and tune feedback,
and a beam dump system with asynchronous dumps and an extraction absorber. Also
the tunnel access system, oxygen deficiency after helium releases, and four
experiments (two general-purpose detectors, a heavy-ion and a forward
experiment) with HV, DAQ, solenoids, delivered and recorded luminosity. Online
physics shows a dimuon Z peak within minutes, and a diphoton Higgs signal that
needs weeks of running (as it did in reality).

18 collider malfunctions include a bad busbar splice that burns through on the
ramp, undetected quenches, a beam dump that does not fire, an access door
forced with beam, UFO storms, RF and cryo trips and detector faults.

![Physics](docs/screenshots/physics.png)

![HSN-1 spallation source](docs/screenshots/spallation.png)

**HSN-1 (1 MW, 25 Hz, 1.2 GeV).** The collider's linac and booster feed a
water-cooled tungsten target whenever HCR-18 is not taking beam for a fill
(HSN-1 pauses during injection and comes back afterwards). A 20 K liquid
hydrogen moderator, refrigerated first by the central cryoplant, and a water
moderator serve six instrument beamlines (SANS, reflectometry, diffraction,
backscattering, imaging, irradiation). Machine protection trips the beam on
target temperature or cooling flow, a warm moderator, hall access or loss of
the injector. The target ages with integrated beam and can breach, venting
spallation products from the cooling water to its own stack (and the plume
model). Faults: target cooling trip, moderator circulator failure, a stuck
shutter (with the hall-access interlock as the last line) and a target leak.

**Site.** Loss of off-site power hits all three facilities at once. The site
overview shows the switchyard, every facility's state, the site boundary dose
and the emergency classification (ALERT, SITE AREA EMERGENCY, GENERAL
EMERGENCY). The alarm banner and summary cover the whole site. SBR-1's
hard-wired annunciator windows are re-transmitted there.

<!-- ja -->
## サイト

![SBR-1 プラント系統図](docs/screenshots/ja/sbr_mimic.png)

**SBR-1（熱出力 180 MW／電気出力 56 MW の沸騰水型原子炉）。** ボイド、ドップラー、キセノン、サマリウムの反応度帰還を持つ6群一点炉動特性。フラッシングと凝縮を伴う2ノードの原子炉圧力容器（液相とドーム蒸気）。ジェットポンプ、気水分離器、乾燥器を持つ再循環ポンプ。ロッドライン、自然循環、密度波振動が成長する**不安定排除領域**を示す**出力-流量マップ**、振動が大きくなると **OPRM** が原子炉をトリップ。熱的制限値 MCPR、LHGR、MAPLHGR。線源領域から出力領域までの核計装（SRM、レンジ切替付き IRM、APRM、LPRM）、制御棒価値ミニマイザと制御棒シーケンス制御系、スクラムアキュムレータ、CRD 水圧系、代替制御棒挿入、ほう酸水注入系。インターロック付きのモードスイッチ。3要素給水制御。MSIV、タービンバイパス、6台の SRV（うち3台が ADS）。ECCS：RCIC、HPCF、炉心スプレイ、RHR（LPCI、停止時冷却、プール冷却、スプレイ）。圧力抑制型格納容器：窒素置換された圧力抑制プールを持つドライウェルとウェットウェル、真空破壊弁、熱容量温度制限、ウェットウェル経由のフィルタベント。冷温停止から系統並列までの現実的な起動。

**シビアアクシデントと SAMG。** 炉心露出、昇温、ジルコニウム酸化と水素発生、溶融、移行、圧力容器破損、溶融炉心とコンクリートの相互作用。ドライウェル、ウェットウェル、原子炉建屋の水素（再結合器、燃焼、建屋の爆発）。INES 推定付きの環境への放出源。SAMG 表示は SAG-1～SAG-6 と SCG-1 を追跡します。消防車と電源車は高台の緊急時資機材置場から来て、圧力容器、ドライウェルスプレイ、区分 I 母線に接続します。

SBR-1 の27種の故障には、不安定領域へ入る再循環ポンプトリップ、スクラム失敗を伴う MSIV 閉、RCIC トリップを伴う給水喪失、SRV の開固着、LOCA、全交流電源喪失、SLC の故障などがあります。

![SBR-1 原子炉：出力-流量マップと制御棒](docs/screenshots/sbr_reactor.png)

![SRR-1 研究炉](docs/screenshots/ja/rr.png)

**SRR-1（2 MW のプール型研究炉）。** 即発温度係数の大きいウラン・ジルコニウム水素化物燃料。調整棒による自動出力制御で 2 MW までの定常運転と、**パルス運転**：1 kW 未満からトランジェント棒を圧縮空気で打ち出すと、出力はミリ秒のペリオドでギガワットを超えて上昇し、燃料温度の上昇で反転します（$2.00 のパルスでピーク約 1.2 GW、半値幅 11 ms）。一次ポンプ、熱交換器、N-16 ディフューザによるプール冷却。シャッターとビーム区域インターロック付きの4つのビームポート。同位体ラボへ送られる I-131 と Sm-153 ターゲットの照射位置。放射化分析用の気送管ラビット。11種の故障（プールライナーの漏えい、ポンプとディフューザのトリップ、トランジェント棒やシャッターの固着、燃料要素の破損、電源喪失）。

![HCR-18 リング概要](docs/screenshots/collider.png)

**HCR-18（周長 18 km、ビームあたり 0.45～4.7 TeV）。** 入射からランプ、スクイーズ、調整を経て安定ビーム、ビームダンプ、ランプダウンまでのビームモード。充填パターン。燃焼、エミッタンス成長、平準化を含むビームパラメータからのルミノシティ。パイルアップ。励磁、1.9 K の極低温、クエンチ保護、エネルギー引き抜き、相互接続スプライスを持つ8つのセクター。マシン保護：マスク可能な入力を持つビームインターロック系、しきい値設定可能なビーム損失モニタ、UFO による損失スパイク、軌道とチューンのフィードバック、非同期ダンプと取り出し吸収体を持つビームダンプ系。トンネル入域管理、ヘリウム放出後の酸素欠乏、4つの実験（汎用検出器2つ、重イオン実験、前方実験）とその高電圧、DAQ、ソレノイド、供給・記録ルミノシティ。オンライン物理表示では数分で二ミュー粒子の Z ピークが、数週間の運転でヒッグスの二光子信号が見えてきます（現実と同様に）。

加速器の18種の故障には、ランプ中に焼損するバスバーの不良スプライス、検出されないクエンチ、作動しないビームダンプ、ビーム中にこじ開けられる入域扉、UFO の嵐、RF と冷凍のトリップ、検出器の故障などがあります。

![物理](docs/screenshots/physics.png)

![HSN-1 核破砕中性子源](docs/screenshots/spallation.png)

**HSN-1（1 MW、25 Hz、1.2 GeV）。** 加速器の線形加速器とブースターは、HCR-18 がフィルのためにビームを取っていないとき、水冷タングステンターゲットにビームを供給します（HSN-1 は入射中は停止し、その後再開します）。中央冷凍設備で冷やす 20 K の液体水素減速材と水減速材が、6本の計測ビームライン（小角散乱、反射率、回折、後方散乱、イメージング、照射）に中性子を供給します。マシン保護はターゲット温度や冷却流量、減速材の昇温、ホール入域、入射器喪失でビームをトリップします。ターゲットは積算ビームとともに劣化し、破損すると冷却水中の核破砕生成物を自身の排気筒へ（そしてプルームモデルへ）放出します。故障：ターゲット冷却トリップ、減速材循環機故障、シャッター固着（最後の防護はホール入域インターロック）、ターゲット漏えい。

**サイト。** 外部電源喪失はすべての施設を同時に襲います。サイト概要には開閉所、各施設の状態、敷地境界線量、緊急時区分（警戒事態、施設敷地緊急事態、全面緊急事態）が表示されます。警報バナーと警報一覧はサイト全体を対象とします。SBR-1 のハードワイヤ警報表示盤の窓もここに再送されます。

<!-- section -->
<!-- en -->
## The site utilities

![Site electrical network](docs/screenshots/site_electrical.png)

**Electrical network.** One 33 kV site bus fed by the 154 kV grid and by
SBR-1. Nine feeders (LSC pulsed power, LSC auxiliaries, HCR-18 powering, the
experiment halls, the cryoplant, the tritium facility, services, hot cells,
offices) carry their facility's real load, about 120 MW with everything cold
and 270 MW during a pulse. SBR-1 runs at a manual set point or **load-follows**
site demand against a contracted import. The LSC's pulsed loads go through a
**flywheel motor-generator** (220 MW, 3.2 GJ); with it out of service the pulse
edges reach the bus, SBR-1's governor swings with them and its loss-of-mains
(RoCoF) relay can trip the generator, which trips the reactor. When the grid is
lost with the island scheme armed, the pre-selected feeders are shed and SBR-1
carries the site as an **island**, with isochronous governor, three-stage
under-frequency load shedding and generator protection; if the frequency
collapses the site bus goes dead. The one-line display has the load-shedding
panel (breakers, island selection, UFLS stage per feeder), synchro-checked
resynchronisation, governor and RoCoF settings, energy and cost accounting.

![Cryoplant](docs/screenshots/cryoplant.png)

**Cryoplant.** Four screw compressors, a cold box and purifier, gas storage, a
liquid-helium dewar and the magnet circuit inventory. It serves the collider
sectors (1.9 K) and the tokamak coils (4.5 K). When capacity drops below the
combined demand the shift chooses which machine to protect: BALANCED, PROTECT
HCR-18 or PROTECT LSC; the other one warms up (collider slow aborts, tokamak TF
margin and quench). Faults: compressor trips, cold box contamination, helium
leaks (oxygen deficiency in the hall) and a blocked purifier.

**Tritium facility.** Three storage beds, isotope separation of the LSC
exhaust, the fuel supply line that keeps the LSC storage topped up, and
atmospheric detritiation. SBR-1 makes a little tritium in its coolant. A book
inventory carried forward from measured transfers is compared with the
measured inventory every hour; the difference (MUF) raises an accountancy
alarm. Bed leaks, column upsets, detritiation fan failures, calorimetry drift
and hidden permeation. The **radioactive waste store** collects arisings from
all facilities and ships consignments.

**Isotopes.** Mo-99, Lu-177 and Ir-192 targets in four SBR-1 reflector
positions on an automatic schedule, and I-131 and Sm-153 from SRR-1; production follows reactor power, then pool
cooling, hot-cell processing and shipment with decay-corrected yield and
revenue. Target cladding failures raise SBR-1 coolant activity; a dropped
target contaminates the hot cell.

**Services.** Weather (diurnal temperature, humidity, heatwaves), four
cooling tower cells whose cold-water temperature sets SBR-1 condenser
performance and the cryoplant aftercoolers, water chemistry and legionella,
fire water, fire pumps and the site fire brigade (which also attends LSC fires
the fixed systems could not put out), and four low areas with sump pumps and
flood barriers (a flooded SBR-1 basement takes out its HPCF pump and a diesel).

![Environment](docs/screenshots/environment.png)

**Environment.** A met mast (wind speed and direction, Pasquill stability)
drives a Gaussian plume model from four stacks onto a ring of twelve fence-line
monitors and three off-site stations (gamma, tritium and iodine in air,
deposition, dose) and onto a live dose-rate map. Environmental samples (air
filters, grass, milk, water) come back from the lab hours later.

![Emergency control centre](docs/screenshots/ecc.png)

**Emergency control centre.** Conditions from all plants and the environment
give a recommended classification; the shift supervisor declares it, works
through the timed notification checklist and orders the site muster to an
assembly point, preferably one the plume is not on. Missing persons are found
by the search teams; the dose at the assembly point is recorded.

**Site events** (instructor and scenarios): thunderstorms with lightning (grid
dips, line trips with auto-reclose, a transformer flashover), earthquakes
(seismic trips, cryo and cooling tower trips, switchyard damage, tritium bed
leaks, fires, missing persons, a small LOCA at high acceleration), heatwaves,
flash floods, heavy snow, typhoons, tsunamis, SCADA outages that blank one
desk's displays (SBR-1's hard-wired annunciator still works) and wind shifts.

**Operations.** SBR-1 burns its fuel: a cycle counter, burn-up in EFPD, a rod
pattern that is withdrawn as the cycle goes on, and a full **refuelling
outage** (shutdown, cooldown on the bypass valves, shutdown cooling on RHR,
head removal and reactor well flooding, fuel moves, reassembly and a fresh
core). A cross-facility **maintenance plan** (the LSC
jobs raise real LSC work orders), written **shift handover** reports, a weekly
**experiment schedule** (pulses, luminosity, energy, isotope deliveries) and a
**site budget** (electricity, helium, waste, staff, maintenance, isotope
revenue).

<!-- ja -->
## 所内ユーティリティ

![所内電気網](docs/screenshots/site_electrical.png)

**電気網。** 154 kV 系統と SBR-1 から受電する1本の 33 kV 所内母線。9本のフィーダー（LSC パルス電源、LSC 補機、HCR-18 励磁、実験ホール、冷凍設備、トリチウム施設、サービス、ホットセル、事務所）が各施設の実負荷を運び、全装置冷却時で約 120 MW、パルス中は 270 MW になります。SBR-1 は手動設定値で運転するか、契約受電量に対して所内需要に**負荷追従**します。LSC のパルス負荷は**フライホイール電動発電機**（220 MW、3.2 GJ）を経由します。これが使用不能だとパルスの立上り・立下りが母線に直接現れ、SBR-1 の調速機がそれに追従し、単独運転検出（RoCoF）リレーが発電機をトリップさせ、原子炉もトリップします。アイランド方式を作動待機にした状態で系統を失うと、あらかじめ選んだフィーダーが遮断され、SBR-1 が**アイランド**として所内を負います（定速度調速機、3段の低周波数負荷遮断、発電機保護）。周波数が崩壊すると所内母線は無電圧になります。単線結線図表示には負荷遮断盤（遮断器、アイランド選択、フィーダーごとの UFLS 段）、同期検定付きの再同期、調速機と RoCoF の設定、電力量と費用の集計があります。

![冷凍設備](docs/screenshots/cryoplant.png)

**冷凍設備。** スクリュー圧縮機4台、コールドボックスと精製器、ガス貯蔵、液体ヘリウムデュワー、磁石回路の在庫。加速器のセクター（1.9 K）とトカマクのコイル（4.5 K）に供給します。能力が合計需要を下回ると、当直はどちらの装置を保護するかを選びます：均等、HCR-18 保護、LSC 保護。もう一方は昇温します（加速器はスロー停止、トカマクは TF 裕度低下とクエンチ）。故障：圧縮機トリップ、コールドボックスの汚染、ヘリウム漏えい（ホールの酸素欠乏）、精製器の閉塞。

**トリチウム施設。** 貯蔵ベッド3基、LSC 排気の同位体分離、LSC の貯蔵量を満たす燃料供給配管、空気中のトリチウム除去。SBR-1 も冷却材中にわずかなトリチウムを作ります。測定された移送から繰り越した帳簿在庫を毎時の測定在庫と比較し、その差（MUF）が計量管理警報を出します。ベッドの漏えい、塔の不調、トリチウム除去ファンの故障、熱量測定のドリフト、隠れた透過。**放射性廃棄物貯蔵庫**は全施設の発生物を集め、出荷します。

**同位体。** SBR-1 の反射体の4か所で自動スケジュールにより照射する Mo-99、Lu-177、Ir-192 ターゲットと、SRR-1 からの I-131 と Sm-153。生産量は原子炉出力に従い、プールでの冷却、ホットセルでの処理、減衰補正した収量と収入での出荷へと進みます。ターゲットの被覆破損は SBR-1 の冷却材放射能を上げ、落としたターゲットはホットセルを汚染します。

**サービス。** 気象（日変化する気温、湿度、猛暑）、冷水温度で SBR-1 の復水器性能と冷凍設備のアフタークーラーが決まる4セルの冷却塔、水質とレジオネラ、消火用水、消火ポンプと所内消防隊（固定設備で消せなかった LSC の火災にも出動）、排水ポンプと防水板を持つ4か所の低所（SBR-1 の地下が浸水すると HPCF ポンプとディーゼル1台を失う）。

![環境](docs/screenshots/environment.png)

**環境。** 気象観測塔（風速・風向、パスキル安定度）が、4本の排気筒からのガウスプルームモデルを駆動し、12台の周辺監視モニタと3か所の敷地外測定局（ガンマ線、空気中のトリチウムとヨウ素、沈着、線量）と、リアルタイムの線量率地図に反映されます。環境試料（空気フィルタ、草、牛乳、水）の結果は数時間後にラボから返ってきます。

![緊急時対策所](docs/screenshots/ecc.png)

**緊急時対策所。** 全プラントと環境の状況から推奨区分が示されます。当直長がそれを宣言し、期限付きの通報チェックリストを進め、できればプルームのかからない集合場所への所内集合を指示します。行方不明者は捜索班が見つけ、集合場所での線量が記録されます。

**サイト事象**（教官とシナリオ）：雷を伴う雷雨（系統電圧低下、自動再閉路付きの送電線トリップ、変圧器のフラッシオーバ）、地震（地震トリップ、冷凍設備と冷却塔のトリップ、開閉所の損傷、トリチウムベッドの漏えい、火災、行方不明者、強い揺れでの小破断 LOCA）、猛暑、鉄砲水、大雪、台風、津波、ある卓の表示を消す SCADA 障害（SBR-1 のハードワイヤ警報表示盤は機能し続ける）、風向の変化。

**運用。** SBR-1 は燃料を燃焼します：サイクルカウンタ、EFPD での燃焼度、サイクルの進行とともに引き抜かれる制御棒パターン、そして完全な**燃料交換停止**（停止、バイパス弁による冷却、RHR による停止時冷却、上蓋の取外しと原子炉ウェルの満水、燃料移動、組立、新しい炉心）。施設横断の**保守計画**（LSC の作業は LSC の実際の作業指示を起票）、書面の**引継ぎ**報告、週間の**実験スケジュール**（パルス、ルミノシティ、電力量、同位体の出荷）、**サイト予算**（電力、ヘリウム、廃棄物、人件費、保守、同位体収入）。

<!-- section -->
<!-- en -->
## Off-site emergency response

![Off-site response](docs/screenshots/offsite.png)

The **PAZ** (5 km) and the **UPZ** (30 km) around the site hold most of the
island's towns. The authorities (all generic: the city office, the prefectural
government, the national nuclear regulator, the national emergency response
headquarters, the police, the island fire headquarters, the coast guard, the
ferry operator, the press) act on what the site tells them: an Article 10
notification for a site area emergency, an Article 15 report for a general
emergency. If the site does not report, the regulator finds the class on the
plant data link half an hour later and says so.

- **Protective actions.** At a site area emergency the PAZ prepares to
  evacuate; at a general emergency the PAZ evacuates and takes stable iodine
  and the UPZ shelters. Monitoring posts in every town trigger evacuation at
  OIL1 (500 uSv/h) and relocation at OIL2 (20 uSv/h). Sheltering and iodine
  cut the doses; every community's dose and the collective dose are tracked.
- **The telephone.** Incoming calls ring and must be answered; the ECC asks
  the prefecture for buses and UPZ iodine, the police for traffic control,
  the ferry operator for a chartered ship and the fire headquarters for an
  ambulance, and reports a provisional **INES** rating.
- **Evacuation.** Cars (in platoons) and buses drive the real road network
  to reception centres in the north or to the ports; ferries carry people off
  the island from Ryotsu and Ogi. Congestion, snow (and closed mountain
  passes), earthquake damage and tsunami flooding slow them down. Fire
  engines and power trucks drive to the site on the same roads.
- **Projected dose.** A 7-day projection over the island from the present
  release and weather.

![3D island map](docs/screenshots/map3d.png)

**3D map.** Terrain, coastline, roads (closed sections in red), the plume,
town dose rates, every vehicle and the ferries, drawn with the workstation's
own renderer (no extra software). Drag to orbit, right-drag to pan, scroll to
zoom, or follow a vehicle.

![Emergency broadcast](docs/screenshots/broadcast.png)

**Emergency broadcast bar.** During a general emergency, a tsunami warning or
an earthquake of JMA intensity 6- or stronger, the fictional broadcaster TSB
(ときそら放送) goes on air across the top of every station: a map strip that
zooms from all of Japan to Sado and Niigata (tsunami warning coasts in JMA
colours, seismic intensity squares, the PAZ and UPZ rings, the plume and the
monitoring posts on a dose-rate scale; map data from Natural Earth, public
domain), a ticker of Japanese headlines with English underneath, an original
alert chime and a newsreader voice reading bulletins at intervals with
Japanese subtitles. It clears when the emergency ends.

<!-- ja -->
## 敷地外の緊急時対応

![敷地外対応](docs/screenshots/ja/offsite.png)

サイト周辺の **PAZ**（5 km）と **UPZ**（30 km）には島の町の大部分が含まれます。関係機関（すべて一般名称：市役所、県庁、原子力規制当局、原子力災害対策本部、警察、島消防本部、海上保安部、フェリー会社、報道機関）は、サイトからの通報に基づいて行動します：施設敷地緊急事態には第10条通報、全面緊急事態には第15条報告。サイトが通報しなければ、30分後に規制当局がプラントデータ伝送でその区分を見つけ、そのことを指摘します。

- **防護措置。** 施設敷地緊急事態では PAZ が避難の準備をし、全面緊急事態では PAZ が避難して安定ヨウ素剤を服用し、UPZ が屋内退避します。各町のモニタリングポストが OIL1（500 µSv/h）で避難、OIL2（20 µSv/h）で一時移転の指示につながります。屋内退避とヨウ素剤は線量を下げます。各地域の線量と集団線量が記録されます。
- **電話。** 着信には応答しなければなりません。緊急時対策所は県にバスと UPZ の安定ヨウ素剤を、警察に交通整理を、フェリー会社に臨時便を、消防本部に救急車を要請し、暫定 **INES** 評価を報告します。
- **避難。** 自家用車（車列単位）とバスが実際の道路網を走って島北部の受入れ施設や港へ向かい、フェリーが両津と小木から島外へ運びます。渋滞、積雪（と峠の通行止め）、地震の被害、津波の冠水で遅れます。消防車と電源車も同じ道路でサイトへ向かいます。
- **予測線量。** 現在の放出と気象から求めた島全体の7日間予測。

![島の3D地図](docs/screenshots/ja/map3d.png)

**3D 地図。** 地形、海岸線、道路（通行止め区間は赤）、プルーム、町の線量率、すべての車両とフェリーを、端末自身の描画機能で表示します（追加のソフトウェアは不要）。ドラッグで回転、右ドラッグで移動、スクロールでズーム。車両を追跡することもできます。

![緊急放送](docs/screenshots/ja/broadcast.png)

**緊急放送バー。** 全面緊急事態、津波警報、または震度6弱以上の地震のとき、架空の放送局 TSB（ときそら放送）がすべての端末の上部で放送を始めます：日本全体から佐渡と新潟へズームする地図（気象庁の配色での津波警報の沿岸、震度の四角、PAZ と UPZ の円、プルーム、線量率の色分けをしたモニタリングポスト。地図データは Natural Earth、パブリックドメイン）、日本語の見出しと英語を下に並べたテロップ、オリジナルの報知音、そして一定間隔で速報を読み上げるニュースの声と日本語字幕。緊急事態が終わると消えます。

<!-- section -->
<!-- en -->
## Japanese operating practice

- **Point and call (指差呼称).** Critical operations (scram reset, mode
  switch, SRV and ADS, firing a pulse, opening a beam shutter ...) show a
  prompt with the phrase to call; the confirmation is recorded and skipped
  calls are counted for the review. Prompts can be turned off in the settings.
- **KY (危険予知) before work.** A maintenance job cannot be released until
  its team has held a danger prediction check: name the hazards and the
  countermeasure. Hazards nobody named lead to near misses (ヒヤリハット) and,
  sometimes, injuries while the work runs.
- **Shift handover meeting (引継ぎ).** The outgoing supervisor opens the
  meeting; plant status, abnormal conditions, limits, work, alarms, schedule
  and safety are each confirmed by the incoming shift, who then takes the
  watch.
- **Mimics** follow Japanese convention: red is running, open or energised,
  green is stopped or closed; annunciator windows are red for major faults
  (重故障), amber for minor (軽故障) and white for status.

<!-- ja -->
## 日本の運転慣行

- **指差呼称。** 重要な操作（スクラムリセット、モードスイッチ、SRV と ADS、パルス発射、ビームシャッター開など）では、呼称する言葉を示す確認が表示されます。確認は記録され、省略された呼称は事後検証のために数えられます。確認表示は設定で切れます。
- **作業前の KY（危険予知）。** 保守作業は、チームが危険予知を行う（危険と対策を挙げる）まで許可できません。誰も挙げなかった危険は、作業中にヒヤリハットや、ときには負傷につながります。
- **引継ぎ会議。** 退勤する当直長が会議を開き、プラント状態、異常、運転制限、作業、警報、予定、安全のそれぞれを出勤する当直が確認してから、当直を引き継ぎます。
- **系統図**は日本式の表記です：赤は運転・開・充電、緑は停止・閉。警報表示盤の窓は重故障が赤、軽故障が黄、状態表示が白です。

<!-- section -->
<!-- en -->
## Training and scenarios

From the main menu or SITE / TRAINING: five guided exercises and twenty
scored challenges. Each prepares its own plant (your site is saved first and
untouched), shows the brief, the steps and hints, scores objectives as they are
met or lost, and grades the run A to F; best scores are kept.

| | |
|---|---|
| Training | LSC-1 first pulse; HCR-18 physics fill; SBR-1 turbine trip and scram; SBR-1 startup to 50 %; SRR-1 $2.00 pulse |
| SBR-1 | stuck-open SRV; station blackout; recirculation pump trip into the instability region; MSIV closure with failure to scram; loss of feedwater with RCIC trips; melt in progress (SAMG) |
| SRR-1 | pool level falling |
| Off-site | snow, a melt and the island's people (ECC, notifications, evacuation, INES) |
| HCR-18 / LSC-1 | quench recovery; access violation; loss of flow at flat-top |
| Site | loss of off-site power; LSC pulse with the flywheel failed; cryoplant trip with both machines cold; tritium release with changing wind; earthquake; heatwave summer peak; island-mode recovery after grid loss |

Every challenge has a test with a scripted crew that passes it, and most have
one showing that doing nothing fails.

<!-- ja -->
## 訓練とシナリオ

メインメニューまたはサイト／訓練から：5つの誘導付き演習と20の採点付きチャレンジ。それぞれが自分のプラントを用意し（あなたのサイトは先に保存され、変更されません）、概要、手順とヒントを表示し、目標の達成・未達を採点して、A～F で評価します。最高得点が保存されます。

| | |
|---|---|
| 訓練 | LSC-1 初回パルス；HCR-18 物理フィル；SBR-1 タービントリップとスクラム；SBR-1 の 50 % までの起動；SRR-1 の $2.00 パルス |
| SBR-1 | SRV の開固着；全交流電源喪失；不安定領域へ入る再循環ポンプトリップ；スクラム失敗を伴う MSIV 閉；RCIC トリップを伴う給水喪失；進行中の炉心溶融（SAMG） |
| SRR-1 | プール水位の低下 |
| 敷地外 | 雪、炉心溶融、島の人々（緊急時対策所、通報、避難、INES） |
| HCR-18 / LSC-1 | クエンチ回復；入域違反；フラットトップでの流量喪失 |
| サイト | 外部電源喪失；フライホイール故障での LSC パルス；両装置冷却中の冷凍設備トリップ；風向が変わる中でのトリチウム放出；地震；夏の猛暑ピーク；系統喪失後のアイランドモード回復 |

どのチャレンジにも、台本どおりの運転員が合格するテストがあり、ほとんどには何もしないと失敗することを示すテストもあります。

<!-- section -->
<!-- en -->
## After-action review

![After-action review](docs/screenshots/aar.png)

Every scenario run is recorded (free play on request): key parameters every
five seconds, every log entry and operator command, the scenario's progress.
SITE / AFTER-ACTION REVIEW replays a recording with a timeline scrubber and
charts, lists what happened around the cursor, compares the run with the
scenario's **ideal response** (each action, when it should have been done and
when it was) and exports a Markdown **shift report** in the display language.
Recordings are kept in `recordings/` in the data directory.

<!-- ja -->
## 事後検証

![事後検証](docs/screenshots/ja/aar.png)

シナリオの実行はすべて記録されます（フリープレイは要求に応じて）：5秒ごとの主要パラメータ、すべてのログと運転操作、シナリオの進行。サイト／事後検証（AAR）は、タイムラインのスライダとグラフで記録を再生し、カーソル付近で起きたことを一覧にし、シナリオの**模範対応**（各操作、いつまでに行うべきだったか、実際にいつ行ったか）と比較し、表示言語の Markdown で**運転報告書**を出力します。記録はデータディレクトリの `recordings/` に保存されます。

<!-- section -->
<!-- en -->
## The tokamak

![LSC-1 plant overview at flat-top](docs/screenshots/overview.png)

### Model

**Plasma.** 1.5-D implicit transport on 41 radial nodes (electron and ion
energy, density), stiff transport normalised to IPB98(y,2), H-mode pedestal
with ELMs, sawteeth, neoclassical tearing modes, impurity radiation (W, Ne, Ar,
N, O) and tungsten accumulation, bootstrap, beam, EC and ohmic current, Bosch-Hale
D-T reactivity. Disruptions with thermal and current quench, halo currents,
runaway electron beams and vertical displacement events. Disruption predictor
and mitigation system (massive gas / shattered pellet).

**Machine.** NBI, ECRH and ICRH with their own trips and failures; gas,
pellets and impurity seeding; superconducting TF and CS with quench detection,
fast discharge and arcing if detection fails; cryoplant and cryostat with quench
line and burst disk; divertor with detachment, surface temperature,
recrystallisation, melting and fatigue.

**Balance of plant.** First wall/blanket and divertor cooling loops (pumps,
pressuriser, inventory, in-vessel and ex-vessel breaks with choked flow,
isolation valves), heat sink and turbine where installed; electrical system
(154 kV grid, main transformers, class IV, III and II buses, emergency diesels
with fail-to-start, station batteries, station blackout); vacuum vessel with
steam, hydrogen from steam-metal reactions, air ingress, dust, deflagration,
and the vessel pressure suppression system with its rupture disk; tritium plant;
confinement zones with detritiation trains, stack release and off-site dose;
activation and decay heat; fire zones with suppression; reliability models for
32 components with latent failures.

**Things that can go wrong**, on their own or from the instructor station (33
malfunctions): loss of coolant in-vessel and ex-vessel, loss of flow, air
ingress, quench with and without detection, helium release into the cryostat,
loss of off-site power, station blackout, fires, tritium leaks, detritiation
failure, heating trips, valve and pellet failures, runaway electron beams,
tungsten flakes, loss of heat sink and more. Accidents progress through the
plant: a cooling pipe rupture in the vessel pressurises it, trips the plasma,
isolates the loop and can burst the rupture disk; a station blackout drops the
plant onto batteries and loses vault confinement if the diesels fail.

### Workstation

![First-wall coolant flow lost, ending in an in-vessel break](docs/screenshots/accident.png)

- **Displays** (ISA-101 hierarchy): Level 1 plant overview; plasma, profiles
  (with simulated Thomson scattering), equilibrium, stability, pulse/PCS; H&CD,
  fuel and exhaust, magnets and cryo, vacuum, cooling, electrical,
  confinement, power plant; protection, tech specs, procedures; maintenance,
  shift log, event reports, historian, alarms, settings. Grey when normal,
  colour only for abnormal conditions. Day and night themes.
- **Faceplates** for pumps, valves, heating systems, diesels, the vessel and
  more: click the equipment on a mimic.
- **Alarm management** (ISA-18.2 / EEMUA 191): 68 rationalised alarms in four
  priorities, each with cause, consequence, operator response and procedure;
  first-up banner, acknowledge, shelving with expiry, flood detection,
  return-to-normal handling.
- **Protection**: plasma protection functions PPS-01..07 and safety-important
  functions SIC-01..03 with bypasses and first-out recording.
- **Technical specifications**: 10 LCOs with operating modes 1-4, completion
  times and entry/exit records.
- **Procedures**: NOP-01..06 (start-up, pulse, dwell, shutdown, surveillance,
  outage) and EOP-01..09 (vacuum loss, LOCA, loss of flow, disruption,
  tritium, quench, helium release, blackout, fire), with step tracking.
- **Maintenance**: work orders with the plant conditions they need (vessel
  vented, TF off ...), surveillance tests, equipment reliability.
- **Event reports** drafted automatically after trips and accidents, with the
  sequence of events and required actions.
- **Roles** (Operator, Supervisor, Engineer, Instructor) with an audit trail,
  shift log, select-then-execute confirmation for safety-relevant commands.
- **Instructor station** (Ctrl+Shift+I): speed, freeze, fast time,
  malfunctions, initial conditions (IC-0 reset, save/load named ICs),
  reliability multiplier, scenario load.

Keys: F5 start pulse, F6 soft stop, F7 fast shutdown, F8 fire DMS, F9 silence,
Shift+F9 acknowledge all, F1 help, Ctrl+Shift+I instructor station.

![Event report](docs/screenshots/reports.png)

<!-- ja -->
## トカマク

![フラットトップ中の LSC-1 プラント概要](docs/screenshots/overview.png)

### モデル

**プラズマ。** 41 の径方向ノード上の 1.5 次元陰的輸送（電子・イオンのエネルギー、密度）、IPB98(y,2) で規格化した硬い輸送、ELM を伴う H モードのペデスタル、鋸歯状振動、新古典テアリングモード、不純物放射（W、Ne、Ar、N、O）とタングステン蓄積、ブートストラップ・ビーム・EC・オーム電流、Bosch-Hale の D-T 反応率。熱クエンチと電流クエンチ、ハロー電流、逃走電子ビーム、垂直移動事象を伴うディスラプション。ディスラプション予測器と緩和系（大量ガス入射／粉砕ペレット）。

**装置。** それぞれのトリップと故障を持つ NBI、ECRH、ICRH。ガス、ペレット、不純物注入。クエンチ検出、急速放電、検出失敗時のアークを伴う超伝導 TF と CS。クエンチラインと破裂板を持つ冷凍設備とクライオスタット。デタッチメント、表面温度、再結晶、溶融、疲労を伴うダイバータ。

**プラント設備。** 第一壁／ブランケットとダイバータの冷却ループ（ポンプ、加圧器、インベントリ、チョーク流を伴う容器内・容器外破断、隔離弁）、設置されていればヒートシンクとタービン。電気系統（154 kV 系統、主変圧器、クラス IV・III・II 母線、起動失敗のある非常用ディーゼル、所内蓄電池、全交流電源喪失）。蒸気、水と金属の反応による水素、空気侵入、ダスト、爆燃を伴う真空容器と、破裂板付きの真空容器圧力抑制系。トリチウム施設。トリチウム除去系統、排気筒放出、敷地外線量を伴う閉じ込め区域。放射化と崩壊熱。消火設備付きの火災区域。潜在故障を含む32機器の信頼性モデル。

**起こりうること**（自然発生または教官卓から、33種の故障）：容器内・容器外の冷却材喪失、流量喪失、空気侵入、検出あり・なしのクエンチ、クライオスタットへのヘリウム放出、外部電源喪失、全交流電源喪失、火災、トリチウム漏えい、トリチウム除去の故障、加熱トリップ、弁とペレットの故障、逃走電子ビーム、タングステン剥離、ヒートシンク喪失など。事故はプラント内を進展します：真空容器内の冷却配管破断は容器を加圧し、プラズマをトリップさせ、ループを隔離し、破裂板を破ることがあります。全交流電源喪失はプラントを蓄電池運転にし、ディーゼルが失敗するとボールトの閉じ込めを失います。

### 端末

![第一壁冷却材流量の喪失から容器内破断へ](docs/screenshots/accident.png)

- **表示**（ISA-101 の階層）：レベル1のプラント概要；プラズマ、分布（模擬トムソン散乱付き）、平衡、安定性、パルス／PCS；加熱・電流駆動、燃料と排気、磁石と冷凍、真空、冷却、電気、閉じ込め、発電所；保護、保安規定、手順書；保守、運転日誌、イベント報告書、ヒストリアン、警報、設定。平常時はグレーで、異常時だけ色が付きます。昼と夜のテーマ。
- **フェースプレート**：ポンプ、弁、加熱系、ディーゼル、真空容器など。系統図の機器をクリックします。
- **警報管理**（ISA-18.2／EEMUA 191）：4段階の優先度に合理化された68の警報。それぞれに原因、影響、運転員の対応、手順があり、最新警報バナー、確認、期限付きの棚上げ、フラッド検出、復帰の扱いがあります。
- **保護**：プラズマ保護機能 PPS-01～07 と安全重要機能 SIC-01～03。バイパスとファーストアウト記録付き。
- **保安規定**：運転モード1～4、完了時間、入出記録を持つ10の LCO。
- **手順書**：NOP-01～06（起動、パルス、休止、停止、サーベイランス、停止作業）と EOP-01～09（真空喪失、LOCA、流量喪失、ディスラプション、トリチウム、クエンチ、ヘリウム放出、全停電、火災）。手順の進捗管理付き。
- **保守**：必要なプラント条件（真空容器ベント、TF 切など）付きの作業指示、サーベイランス試験、機器信頼性。
- **イベント報告書**：トリップや事故の後に自動作成され、事象の時系列と要求措置を含みます。
- **役割**（運転員、当直長、技術者、教官）と監査証跡、運転日誌、安全上重要な操作の選択後実行の確認。
- **教官卓**（Ctrl+Shift+I）：速度、凍結、高速時間、故障、初期条件（IC-0 リセット、名前付き IC の保存・読込）、信頼性倍率、シナリオ読込。

キー：F5 パルス開始、F6 ソフトストップ、F7 急速停止、F8 DMS 発射、F9 消音、Shift+F9 全確認、F1 ヘルプ、Ctrl+Shift+I 教官卓。

![イベント報告書](docs/screenshots/reports.png)

<!-- section -->
<!-- en -->
## Sound

All plant sound is synthesised from the plant state: transformer hum (follows
the TF and heating load), cryoplant compressors, coolant pumps, turbine,
high-voltage whine from the heating supplies, gas injection hiss, ventilation,
UPS inverter whine. It changes as the plant does and goes nearly silent in a
station blackout. Events are heard as well: pellet injection, a structure-borne
thump on disruptions, a deep rumble for a TF dump, steam release or
deflagration. SBR-1 adds its recirculation pumps and turbine hall, steam roaring through
the SRVs and the filtered vent, the clunk of a scram and hydrogen burns; SRR-1
its pool pump and N-16 diffuser and the crack and thud of a pulse; the
collider its klystron buzz and cryo compressors, beam dumps and quenches.

Each facility has its own alarm voice. The **tokamak** control room annunciates
Japanese-style: soft struck-bell tones by priority (a single chime for low, a
two-note "pin-pon" for medium, rising arpeggios repeated for high, a quick
triple chime for a protection trip), a fast alternating high-low chime run on
disruptions, its PA calls framed by a rising four-note chime before and a
falling one after, and a slow wail siren (long rise, hold, long fall) for its
emergencies. The **collider** plays dry marimba motifs by priority and
announces serious alarms ("Collider alarm ..."); **SRR-1** uses slow
descending vibraphone bells and its own spoken calls; **site utilities** use their own industrial tones (a pulsed
two-tone warble for high, a wavering tone for medium, a short upward blip for
low); a site-wide emergency sounds the fast rising and falling siren everywhere.
The SBR-1 control room has a hard-wired annunciator with an electric **alarm
bell** that rings until silenced or acknowledged, a ringback buzzer when
windows clear, and a containment evacuation horn. The broadcaster has its own
alert chime and newsreader. The PA announcer reads emergency
announcements through a band-limited, compressed, reverberant chain with a
chime, in plant-announcer style ("Attention all personnel..."), repeating
emergency calls every 45 s until acknowledged; narrator mode (settings) adds the
consequence and the expected control room response to each call.

The sound follows where you are working. The facility on display (tokamak,
collider, SBR-1, SRR-1 or utilities) is heard in full and the rest of the site comes
through the walls: its machinery at a third of the level, and its alarms
low-passed and quiet, so you still notice trouble next door without it drowning
your own annunciator. The site overview, ECC and operations displays put you in
the site control room, where everything is heard at about three-quarters level.

Volumes, mute and narrator mode are under SETTINGS; `toksim gui --mute` or
`TOKSIM_AUDIO=off` disable audio.

`toksim audio-check --out check.wav` renders the whole signal set and a PA test
call to a WAV file and prints levels, to check a workstation's audio and voice
without running the plant.

<!-- ja -->
## 音

プラントの音はすべてプラントの状態から合成されます：変圧器のうなり（TF と加熱の負荷に従う）、冷凍圧縮機、冷却材ポンプ、タービン、加熱電源の高電圧の鳴き、ガス注入の噴出音、換気、UPS インバータの鳴き。プラントの変化とともに音も変わり、全交流電源喪失ではほぼ無音になります。事象も聞こえます：ペレット入射、ディスラプションでの構造伝搬のドンという音、TF ダンプ、蒸気放出、爆燃での低いうなり。SBR-1 では再循環ポンプとタービン建屋、SRV とフィルタベントを吹き抜ける蒸気の轟音、スクラムのガシャンという音、水素燃焼が加わり、SRR-1 ではプールポンプと N-16 ディフューザ、パルスのパンという破裂音とドンという衝撃が、加速器ではクライストロンのうなりと冷凍圧縮機、ビームダンプ、クエンチが加わります。

施設ごとに警報の声があります。**トカマク**の制御室は日本式に報知します：優先度に応じた柔らかい打鐘音（低はチャイム1つ、中は2音の「ピンポン」、高は上昇するアルペジオの繰返し、保護トリップは速い3連チャイム）、ディスラプションでは高低の速い交互チャイム、所内放送の前には上昇する4音チャイム、後には下降する4音チャイム、そして緊急時にはゆっくりした吹鳴（長い上昇、保持、長い下降）。**加速器**は優先度に応じた乾いたマリンバの旋律で、重大な警報は声で知らせます（「Collider alarm ...」）。**SRR-1** はゆっくり下降するビブラフォンの鐘と独自の音声呼出しを使います。**所内ユーティリティ**は独自の工業用の音（高は断続する2音の震え音、中は揺れる音、低は短い上昇音）を使い、サイト全体の緊急事態ではどこでも速く上下するサイレンが鳴ります。SBR-1 の制御室には、消音か確認するまで鳴り続ける電気式**警報ベル**付きのハードワイヤ警報表示盤、窓が復帰したときのリングバックブザー、格納容器退避ホーンがあります。放送局には独自の報知音とニュースの声があります。放送装置は、帯域制限、圧縮、残響をかけた構内放送の音で、チャイム付きで緊急放送を読み上げ（「Attention all personnel...」）、確認されるまで45秒ごとに緊急放送を繰り返します。ナレーターモード（設定）では各放送に影響と制御室に期待される対応を加えます。

音は作業している場所に従います。表示中の施設（トカマク、加速器、SBR-1、SRR-1、ユーティリティ）の音は最大音量で、サイトの他の部分は壁越しに聞こえます：機械音は3分の1の音量で、警報は低域通過して小さく。隣の異常には気づけますが、自分の警報表示盤がかき消されることはありません。サイト概要、緊急時対策所、運用の表示ではサイト制御室にいることになり、すべてが約4分の3の音量で聞こえます。

音量、ミュート、ナレーターモードは設定にあります。`toksim gui --mute` または `TOKSIM_AUDIO=off` で音を止められます。

`toksim audio-check --out check.wav` は信号一式と構内放送の試験呼出しを WAV ファイルに書き出してレベルを表示します。プラントを動かさずに端末の音響と音声を確認できます。

<!-- section -->
<!-- en -->
## Language, help and accessibility

- **Japanese and English.** SETTINGS > language switches every display,
  alarm, procedure, scenario, report and menu at once (a pseudo-locale shows
  untranslated text). Japanese text uses the bundled Noto Sans JP (SIL Open
  Font License). Plant tags and units stay as they are. The voices speak
  English; every spoken call and bulletin is subtitled in Japanese. The
  catalogue is `crates/toksim/i18n/ja.tsv`; a test checks that every
  user-visible string has a translation.
- **Help.** F1 opens help for the display you are on; SITE / MANUAL shows
  this manual in the display language.
- **Accessibility.** A high-contrast theme, colour-blind-safe (Okabe-Ito)
  alarm and trend colours, text contrast checked against WCAG 2.2 AA, alarm
  priorities always shown as text as well as colour, visible keyboard focus,
  full keyboard operation (Tab, Shift+Tab, Enter, Space, Esc, F-keys) and
  controls at least 24 px tall (WCAG 2.2 target size; SETTINGS > compact
  controls gives the denser layout of earlier versions).
- **Diagnostics.** SITE / DIAGNOSTICS shows the version, the data files and
  their backups, simulation timing, the network connection and the recent
  log. Include it when you report a problem.

![Diagnostics](docs/screenshots/diagnostics.png)

<!-- ja -->
## 言語、ヘルプ、アクセシビリティ

- **日本語と英語。** 設定 > 言語で、すべての表示、警報、手順、シナリオ、報告書、メニューが一度に切り替わります（疑似ロケールでは未翻訳の文字列が目立ちます）。日本語の表示には同梱の Noto Sans JP（SIL Open Font License）を使います。プラントのタグと単位はそのままです。音声は英語で話し、すべての音声呼出しと速報には日本語字幕が付きます。翻訳カタログは `crates/toksim/i18n/ja.tsv` で、利用者に見えるすべての文字列に翻訳があることをテストで確認しています。
- **ヘルプ。** F1 で表示中の画面のヘルプが開きます。サイト／マニュアルでこのマニュアルを表示言語で読めます。
- **アクセシビリティ。** 高コントラストテーマ、色覚多様性に配慮した（Okabe-Ito）警報とトレンドの配色、WCAG 2.2 AA に照らして確認した文字のコントラスト、色だけでなく文字でも示す警報の優先度、見えるキーボードフォーカス、キーボードだけでの操作（Tab、Shift+Tab、Enter、Space、Esc、ファンクションキー）、高さ 24 px 以上の操作部品（WCAG 2.2 のターゲットサイズ。設定の「コンパクト表示」で以前の密な配置に戻せます）。
- **診断。** サイト／診断で、バージョン、データファイルとそのバックアップ、シミュレーションの処理時間、ネットワーク接続、最近のログを確認できます。不具合を報告するときに添えてください。

![診断](docs/screenshots/ja/diagnostics.png)

<!-- section -->
<!-- en -->
## Persistence

The site is saved in the data directory's `plants/` (normally
`~/.local/share/toksim/plants/`, `%APPDATA%\toksim\plants` on Windows): one tokamak plant per scenario
(`<plant>.toksim` plus its historian `<plant>.hist`) and the rest of the site
(`site.toksim`: collider, SBR-1, SRR-1, site utilities, the off-site
response, intercom; `collider.hist`, `smr.hist`, `site.hist`). Settings and best scenario scores are kept in
`settings.json` and `scores.json`; scenario runs are never saved over the site. The
station that runs the site (or `toksim server`) saves every 5 minutes of plant
time, every 2 minutes of wall time, after each tokamak pulse, on exit and on
SIGINT/SIGTERM. Joined stations save nothing.

Every save is written in full before it replaces the previous one, and the
three previous versions are kept (`site.toksim.1` .. `.3`); a damaged save is
replaced by its newest readable backup automatically. Saves from older
versions are converted when they load. If one part of the site cannot be read,
only that part starts fresh and the message says which. Should TOKSIM ever
crash, it writes a report and an emergency save of the site to `crash/` in the
data directory.

Reset at any time from the instructor station: **IC-0** for the tokamak, the
collider, SBR-1, SRR-1, the site utilities or the whole site replaces it with an as-built one (the old
state is kept as a timestamped `.bak`). `toksim gui --fresh` starts a fresh site.
Named site initial conditions go to `~/.local/share/toksim/ics/`. Pulse archives
(CSV per pulse) go to `~/.local/share/toksim/pulses/`.

<!-- ja -->
## 保存

サイトはデータディレクトリの `plants/`（通常 `~/.local/share/toksim/plants/`、Windows では `%APPDATA%\toksim\plants`）に保存されます：トカマク構成ごとに1つのトカマクプラント（`<plant>.toksim` とそのヒストリアン `<plant>.hist`）と、サイトの残り（`site.toksim`：加速器、SBR-1、SRR-1、所内ユーティリティ、敷地外対応、インターホン；`collider.hist`、`smr.hist`、`site.hist`）。設定とシナリオの最高得点は `settings.json` と `scores.json` に保存され、シナリオの実行がサイトを上書きすることはありません。サイトを運転している端末（または `toksim server`）は、プラント時間5分ごと、実時間2分ごと、トカマクのパルスごと、終了時、SIGINT／SIGTERM 受信時に保存します。参加している端末は何も保存しません。

保存は新しい内容をすべて書き終えてから前の保存と置き換え、直前の3世代を残します（`site.toksim.1`～`.3`）。壊れた保存は、読める最新のバックアップに自動で置き換わります。古いバージョンの保存は読み込み時に変換されます。サイトの一部が読めない場合はその部分だけが初期状態に戻り、どの部分かがメッセージに表示されます。万一 TOKSIM がクラッシュした場合は、データディレクトリの `crash/` にレポートとサイトの緊急保存を書き出します。

いつでも教官卓からリセットできます：トカマク、加速器、SBR-1、SRR-1、所内ユーティリティ、またはサイト全体の **IC-0** で竣工時の状態に置き換わります（古い状態はタイムスタンプ付きの `.bak` として残ります）。`toksim gui --fresh` は新しいサイトで始めます。名前付きのサイト初期条件は `~/.local/share/toksim/ics/` に、パルスのアーカイブ（パルスごとの CSV）は `~/.local/share/toksim/pulses/` に保存されます。

<!-- section -->
<!-- en -->
## Headless runs

```bash
toksim run large-sc-tokamak --pulses 3 --flattop 300 --csv trend.csv
toksim run compact-hts --malfunction loca_in_l --max-time 400
toksim run demo-class --save-state ~/.local/share/toksim/plants/demo-class.toksim
```

`--malfunction` inserts a malfunction at flat-top; `--save-state` writes a
plant state (and its historian) that the workstation or the instructor station
can load. Event reports are printed at the end of a run.

<!-- ja -->
## ヘッドレス実行

```bash
toksim run large-sc-tokamak --pulses 3 --flattop 300 --csv trend.csv
toksim run compact-hts --malfunction loca_in_l --max-time 400
toksim run demo-class --save-state ~/.local/share/toksim/plants/demo-class.toksim
```

`--malfunction` はフラットトップで故障を挿入し、`--save-state` は端末や教官卓で読み込めるプラントの状態（とヒストリアン）を書き出します。実行の最後にイベント報告書が表示されます。

<!-- section -->
<!-- en -->
## Continuous integration and releases

GitHub Actions check every push on Linux, Windows and macOS
(`.github/workflows/ci.yml`): formatting, clippy, documentation, the tests
(including golden scenario traces, display snapshots and the translation check),
80 % coverage, licences and advisories, a multiplayer soak, the container image
and the Nix flake; fuzzing runs weekly and an hour-long soak nightly. A tagged
release (`v*`) builds the Linux tarball and AppImage, the Windows zip and MSI
and the macOS bundle with Piper, both voices, the Japanese font and the
manuals, with checksums, an SBOM and build provenance
(`.github/workflows/release.yml`). The developer guide is in `docs/dev`
(`mdbook serve docs/dev`).

<!-- ja -->
## 継続的インテグレーションとリリース

GitHub Actions がプッシュのたびに Linux、Windows、macOS で検査します（`.github/workflows/ci.yml`）：書式、clippy、ドキュメント、テスト（シナリオのゴールデントレース、画面スナップショット、翻訳チェックを含む）、80 % のカバレッジ、ライセンスと脆弱性情報、マルチプレイの耐久試験、コンテナイメージ、Nix flake。ファジングは毎週、1時間の耐久試験は毎晩実行します。タグ付きのリリース（`v*`）では、Piper、両方の音声、日本語フォント、マニュアルを含む Linux の tar アーカイブと AppImage、Windows の zip と MSI、macOS 版を、チェックサム、SBOM、ビルド来歴とともに作ります（`.github/workflows/release.yml`）。開発者ガイドは `docs/dev` にあります（`mdbook serve docs/dev`）。

<!-- section -->
<!-- en -->
## Source

```
crates/toksim-core   simulation, no UI: tokamak (physics, plant, control, safety, engine),
                     collider/, smr/ (SBR-1), rr/ (SRR-1), site/, offsite/, broadcast.rs,
                     aar/, geo.rs (Sado), clock.rs (JST)
crates/toksim        CLI, egui workstation, instructor station, audio, persistence,
                     net.rs (multi-station protocol, server and client), i18n
tools/               map data builders (Sado, Japan), i18n wrapper
scenarios/           built-in scenario files
nix/package.nix      Nix package
legacy/python/       TOKSIM 1.x (Python/Qt), kept for reference
```

The whole site runs at several hundred times real time on one core (about
20-100 us per 10 ms step; the collider and the reactors add a few microseconds).
Tests cover the tokamak reference bands, SBR-1 transients and its startup
from cold, SRR-1 steady state and pulses, collider fills and machine
protection, the off-site response and evacuation, the broadcast bar, the
after-action recorder, site coupling, a two-station network session and the
Japanese translation coverage. Its plasma model reproduces the Python
version's flat-top results (tests in `crates/toksim-core/tests/bands.rs`).
<!-- ja -->
## ソース

```
crates/toksim-core   simulation, no UI: tokamak (physics, plant, control, safety, engine),
                     collider/, smr/ (SBR-1), rr/ (SRR-1), site/, offsite/, broadcast.rs,
                     aar/, geo.rs (Sado), clock.rs (JST)
crates/toksim        CLI, egui workstation, instructor station, audio, persistence,
                     net.rs (multi-station protocol, server and client), i18n
tools/               map data builders (Sado, Japan), i18n wrapper
scenarios/           built-in scenario files
nix/package.nix      Nix package
legacy/python/       TOKSIM 1.x (Python/Qt), kept for reference
```

サイト全体は1コアで実時間の数百倍の速さで動きます（10 ms ステップあたり約 20～100 µs。加速器と原子炉が数マイクロ秒を加える）。テストは、トカマクの基準帯、SBR-1 の過渡と冷温からの起動、SRR-1 の定常運転とパルス、加速器のフィルとマシン保護、敷地外対応と避難、緊急放送バー、事後検証の記録器、サイトの結合、2端末のネットワークセッション、日本語翻訳の網羅を対象としています。プラズマモデルは Python 版のフラットトップの結果を再現します（テストは `crates/toksim-core/tests/bands.rs`）。
