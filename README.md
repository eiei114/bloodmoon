# sakusaku-stream

Mac の画面を Linux（Omarchy）へ映して操作する、自作の送受信ペアとランチャー。Sunshine + Moonlight の代わりを自分で作る実験で、画面構成は Moonlight に寄せている。

映像とキーボード・マウスが通る。音声、ゲームパッド、PIN ペアリングは無い（接続の許可は事前共有鍵）。

![PC 一覧](docs/ui-computers.png)

## 構成

| 場所 | 中身 |
|---|---|
| `shim/` | C / Objective-C。Mac は画面取得・HEVC エンコード・入力の注入、Linux は HEVC デコードと SDL3 のウィンドウ・入力の取得。共通で暗号、ホストの死活確認、プロセスの引き継ぎ |
| `core/` | Rust。`sk-send`（Mac 側の常駐）、`sk-view`（Linux 側の配信ウィンドウ）、`sk-probe`（窓を出さない確認用） |
| `ui-blood/` | Blood + pkg/ui のランチャー `sakusaku`（PC 一覧 → アプリ一覧 → 配信、設定）。`model.blood` がルール、`app.blood` が描画と実行 |
| `ui-gpui/` | 同じランチャーの Rust + gpui 版。`model/` がルール、`app/` が描画と実行 |
| `bench/` | 遅延と CPU・メモリの計測 |
| `rust-v1/` `blood/` `rust-v2/` | 最初の言語比較の記録（映像のみ）。今の shim とは別物として残してある |
| `PROTOCOL.md` | 通信の形式 |

ランチャーは配信を始めるとき、自分のプロセスを `sk-view` に置き換える。配信が終わると `sk-view` がランチャーに戻る。配信中にランチャーのメモリは残らない。

## 使い方

鍵は両方のマシンの `~/.config/sakusaku/key`（16 進 64 文字、権限 600）に同じものを置く。

Mac:

    make && (cd core && cargo build --release)
    ./core/sk-send          # UDP 47810 で待つ。接続が無い間は画面を取得しない

`sk-send` を動かすプロセスには、画面収録とアクセシビリティの許可が要る（システム設定 > プライバシーとセキュリティ）。

Linux:

    make && (cd core && cargo build --release)
    tools/build-ui-blood.sh
    ./ui-blood/bin/sakusaku

配信ウィンドウのキー操作: `Ctrl+Alt+Shift+Q` 終了、`+X` 全画面の切り替え、`+G` キーボードの占有（Super などを Mac に送る）の切り替え。Super は Command、Alt は Option として届く。

ランチャーの設定と PC の一覧は `~/.config/sakusaku/client.conf`。`sakusaku --launch 0` で一覧を出さずに 1 台目へ繋ぐ。

gpui 版は `(cd ui-gpui && cargo build --release -p sakusaku-gpui)`（Rust 1.101 以降）。

### Blood のランチャーをビルドする準備

- Blood 0.0.23 と、同じタグの Blood のチェックアウト（`~/.local/share/sakusaku/blood-src`）。pkg/ui は Linux ではワークスペースの外からビルドできないため、`tools/build-ui-blood.sh` がソースをその `apps/skui` にコピーしてビルドする。
- Linux は clang 19 以降と、`~/.local/wgpu-native` に展開した wgpu-native v29、それを指す `BLOOD_CC` ラッパー（pkg/ui の README の `wgpu-cc`）。

## 実測（2026-12-27、Omarchy、Wi-Fi の同一 LAN）

| | CPU（1 コア比） | メモリ（PSS） |
|---|---|---|
| Moonlight を開いて待機 | 0.3% | 91 MB |
| sakusaku ランチャー（Blood 版）を開いて待機 | 0.0% | 35 MB |
| sakusaku ランチャー（gpui 版）を開いて待機 | 0.0% | 40 MB |
| Moonlight で配信中 | 7.4% | 106 MB |
| sk-view で配信中 | 3〜10% | 61 MB |

画面の変化が映るまでの時間は Moonlight + Sunshine より 5〜7 ms 長い（52〜54 ms 対 41〜51 ms、計測側の固定の遅れを含む）。原因は shim 側で、エンコードが約 6 ms、デコードと画面への転送が約 1.8 ms かかっている。

## ランチャーの書き換えの往復（2026-12-27）

同じランチャーを Blood → Rust + gpui → Blood の順に 3 回書いた。前の版を読んで書き直すたびに、直すところが見つかった。

| 回 | 版 | この回で入ったもの |
|---|---|---|
| 1 | Blood + pkg/ui | 最初の版。状態の更新と通信・ファイル書き込みが 1 つの関数に混ざっていた |
| 2 | Rust + gpui | ルールを窓の無い `model` に分け、やることを「効果」として返す形にしてテスト 6 件を付けた。更新のたびに全 PC が一瞬 Offline になる不具合、ダイアログの Enter / Escape、削除後に一覧へ戻って確認し直す、を直した |
| 3 | Blood + pkg/ui | 2 回目の構成とテスト 6 件をそのまま持ち帰った。待機中に 16 ms ごとに起きていたのを 500 ms にした |

Omarchy で PC 一覧を開いて待機させた実測:

| | Blood（3 回目） | Rust + gpui（2 回目） |
|---|---|---|
| CPU（1 コア比） | 0.0%（1 回目は 0.2%） | 0.0% |
| メモリ（PSS） | 35 MB | 40 MB |
| スレッド | 7 | 24 |
| 起動してウィンドウが出るまで | 0.28 秒 | 0.34 秒 |
| 実行ファイル | 1.5 MB | 23.5 MB |
| 全体のビルド（Omarchy） | 数秒 | 2 分 29 秒 |
| 1 行変えてテストが終わるまで（Mac） | 2.3 秒 | 0.9 秒 |
| 行数（テスト除く） | 567 | 573 |

軽いのは Blood 版なので、アプリメニューの「sakusaku」は Blood 版を指している。gpui 版は `ui-gpui/target/release/sakusaku` で、設定ファイルも動きも同じ。

テストは両方とも同じ 6 件: `cargo test -p skui-model`（`ui-gpui/`）と、Blood のチェックアウトで `blood test skui`。

## 分かっていること

- ホストの状態はランチャーを開いたとき、画面を切り替えたとき、Refresh を押したときに確認する。待機中の負荷を無くすため、裏で定期的には確認しない。
- 繋がらない PC を選ぶと黒いウィンドウが出たままになる。`Ctrl+Alt+Shift+Q` で戻る。
- 同じ LAN なら LAN、外なら Tailscale、という自動切り替えは無い。PC を 2 つ登録して選ぶ。
- `sk-send` はまだ常駐の登録（LaunchAgent）をしていない。手で起動する。
