<p align="center"><img src="docs/brand/bloodmoon-icon.svg" width="128" alt=""></p>

<h1 align="center">bloodmoon</h1>

MacをLinuxのデスクトップから操作する、小さな画面配信のペアとランチャー。[Blood](https://github.com/anomalyco/blood)で書いてある。

MacBookをLinuxのノートから使うのにSunshine + Moonlightを使っていたのを、自分用に作り直した。Mac側の送信、Linux側の配信ウィンドウ、ランチャーの3つ。映像、音声、キーボードとマウスが通る。自分のマシンでは今これがSunshineとMoonlightの代わりに動いている。

![ランチャーのPC一覧](docs/ui-computers.png)

名前は、Bloodで書いたMoonlight、から。

自分用の道具で、わざと小さくしてある。Macの画面は1つ、見る側は同時に1台、ペアリングの代わりに事前共有鍵、ゲームパッドは無い。

## 構成

| 部品 | 動く場所 | すること |
|---|---|---|
| `bloodmoon-send`（[send-blood/](send-blood)） | macOS、Appleシリコン | ログイン時に起動する常駐。画面の取得（ScreenCaptureKit）、HEVCエンコード（VideoToolbox）、Core Audioのタップで取ったシステムの音をOpusで送信、キーボードとマウスの注入。見る側がいない間は何も取得しない |
| `bloodmoon-view`（[view-blood/](view-blood)） | Linux、Wayland | 配信ウィンドウ。VAAPIでデコードし、メインメモリを通さずに表示（dmabufからOpenGL）。音はSDLで再生。入力を送る |
| `bloodmoon`（[ui-blood/](ui-blood)） | Linux | Moonlightに寄せた構成のランチャー（PC一覧、アプリ一覧、設定）。配信を始めるとランチャーのプロセスが配信ウィンドウに置き換わり、終わるとランチャーに戻る |
| [shim/](shim) | 両方 | 少しのC。暗号（Monocypher）、時計、ホストの死活確認、プロセスの引き継ぎ |

## 数字

自分のマシンでの実測（MacBook ProからHyprlandのLinuxノートへ、Wi-Fi、1280x832の60fps）。測り方と残りの数字は[docs/measurements.md](docs/measurements.md)。

| Linux側 | Moonlight | bloodmoon |
|---|---|---|
| 開いて待機 | CPU 0.3%、91MB | CPU 0.0%、35MB |
| 配信中 | CPU 7.4%、106MB | CPU 約5%、45MB |
| Macの変化が映るまでの時間 | 測定のばらつき（5ms）の中で同じ | |

- 実行ファイルは送信側528KB、配信ウィンドウ546KB、ランチャー1.5MB
- 送信側の待機中はCPU 0%、9MB
- 全画面ではHyprlandのルール1つでコンポジタの待ちが半分になる（平均19.8ms→9.9ms）
- 音は鳴ってから推定55〜65msで届く

Moonlightより速くはない。小さくて、自分で直せる。

## 始め方

両方のマシンの`~/.config/bloodmoon/key`に同じ鍵（16進64文字）を置く。

```sh
mkdir -p ~/.config/bloodmoon && head -c 32 /dev/urandom | xxd -p -c 64 > ~/.config/bloodmoon/key && chmod 600 ~/.config/bloodmoon/key
```

Mac（[docs/setup-mac.md](docs/setup-mac.md)）:

```sh
make
tools/install-mac-service.sh    # bloodmoon-sendをビルドして常駐として入れる
```

Linux（[docs/setup-linux.md](docs/setup-linux.md)）:

```sh
make
tools/build-view-blood.sh
tools/build-ui-blood.sh
./ui-blood/bin/bloodmoon
```

ランチャーでMacのアドレスを追加してクリックする。配信ウィンドウでは`Ctrl+Alt+Shift+Q`で終了、`Ctrl+Alt+Shift+X`で全画面の切り替え、`Ctrl+Alt+Shift+G`でキーボードの占有（SuperがCommandとしてMacに届く）。配信ウィンドウのフォーカスが外れると（別ウィンドウを操作、別ワークスペース、最小化）、配信は一時停止し、Mac側も画面取得と送信を止める。フォーカスが戻ると自動で再接続する。詳しくは[docs/usage.md](docs/usage.md)。

[mise](https://mise.jdx.dev)を使う場合（`mise.toml`でBlood 0.0.23を固定）：

```sh
mise install
mise run build
mise run install    # macOSはログイン常駐、Linuxは~/.localへパッケージ導入
```

`mise run package`でこのマシン向けのパッケージを作る。macOSは送信側のDMG、Linuxはランチャー・配信ウィンドウ・wgpu-native・アイコン・`install.sh`をまとめた移動可能な tar.gz。

## ドキュメント

説明は英語で書いてある。

| | |
|---|---|
| [Macのセットアップ](docs/setup-mac.md) | 送信側のビルド、常駐、2つの許可 |
| [Linuxのセットアップ](docs/setup-linux.md) | パッケージ、Bloodのツールチェーン、ランチャー、Hyprlandの全画面ルール |
| [使い方](docs/usage.md) | ランチャー、設定、キー操作、コマンドの引数 |
| [仕組み](docs/architecture.md) | 映像と音の通り道、設計の判断、鍵が守るもの |
| [プロトコル](docs/protocol.md) | データグラムの形式 |
| [計測](docs/measurements.md) | すべての数字と測り方 |
| [書き直しのリレー](docs/rewrite-relay.md) | 各部品をRustとBloodで交互に書いた記録と、そこで見つかったもの |
| [困ったとき](docs/troubleshooting.md) | 繋がらない、映らない、音が出ない |
| [作業の記録](docs/notes-ja.md) | 作っていた2日間の日本語の記録（当時の名前のまま） |

## RustとBlood

3つの部品はどれもRustとBloodで交互に3回ずつ書き、そのたびに前の版と測り比べた。速さもメモリもどちらの言語でも同じで、効いたのは設計のほうだった（映像をコピーしない、配信ウィンドウを1スレッドにする、ソケットで眠る）。移植のたびに元の版の直すところも見つかった。最後はBlood版を残してRust版を消した。Rust版は履歴の[`with-rust`](../../tree/with-rust)タグにある。経緯は[docs/rewrite-relay.md](docs/rewrite-relay.md)。

## できないこと

- 送信側はmacOS 14.2以降のAppleシリコンのMacが要る。配信ウィンドウとランチャーはIntelのGPUのHyprland（Wayland）で確認している
- 画面は1つ、見る側は同時に1台。ゲームパッド、クリップボード、ファイル転送は無い
- 接続の許可は事前共有鍵。ペアリングもユーザーの一覧も無い
- LANとTailscaleの両方で届くMacは2つ登録する。自動では切り替わらない
- 長時間の利用とMacの再起動後の動作はあまり試していない

## ライセンス

[MIT](LICENSE)。同梱の[Monocypher](shim/vendor/monocypher)はそれ自身のライセンス（BSD-2-ClauseまたはCC0-1.0）。
