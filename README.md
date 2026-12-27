# sakusaku-stream

Mac の画面を Linux（Omarchy）へ映して操作する、自作の送受信ペアとランチャー。Sunshine + Moonlight の代わりを自分で作る実験で、画面構成は Moonlight に寄せている。

映像とキーボード・マウスが通る。音声、ゲームパッド、PIN ペアリングは無い（接続の許可は事前共有鍵）。

![PC 一覧](docs/ui-computers.png)

## 構成

| 場所 | 中身 |
|---|---|
| `shim/` | C / Objective-C。Mac は画面取得・HEVC エンコード・入力の注入、Linux は HEVC デコードと SDL3 のウィンドウ・入力の取得。共通で暗号、ホストの死活確認、プロセスの引き継ぎ |
| `core/` | Rust。`sk-send`（Mac 側の常駐）、`sk-view`（Linux 側の配信ウィンドウ）、`sk-probe`（窓を出さない確認用） |
| `ui-blood/` | Blood + pkg/ui のランチャー `sakusaku`（PC 一覧 → アプリ一覧 → 配信、設定） |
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

### Blood のランチャーをビルドする準備

- Blood 0.0.23 と、同じタグの Blood のチェックアウト（`~/.local/share/sakusaku/blood-src`）。pkg/ui は Linux ではワークスペースの外からビルドできないため、`tools/build-ui-blood.sh` がソースをその `apps/skui` にコピーしてビルドする。
- Linux は clang 19 以降と、`~/.local/wgpu-native` に展開した wgpu-native v29、それを指す `BLOOD_CC` ラッパー（pkg/ui の README の `wgpu-cc`）。

## 実測（2026-12-27、Omarchy、Wi-Fi の同一 LAN）

| | CPU（1 コア比） | メモリ（PSS） |
|---|---|---|
| Moonlight を開いて待機 | 0.3% | 91 MB |
| sakusaku ランチャーを開いて待機 | 0.0〜0.2% | 35 MB |
| gpui 0.3.0 の最小ウィンドウ（比較用） | 0.0% | 49 MB |
| Moonlight で配信中 | 7.4% | 106 MB |
| sk-view で配信中 | 3〜10% | 61 MB |

画面の変化が映るまでの時間は Moonlight + Sunshine より 5〜7 ms 長い（52〜54 ms 対 41〜51 ms、計測側の固定の遅れを含む）。原因は shim 側で、エンコードが約 6 ms、デコードと画面への転送が約 1.8 ms かかっている。

## 分かっていること

- ホストの状態はランチャーを開いたとき、画面を切り替えたとき、Refresh を押したときに確認する。待機中の負荷を無くすため、裏で定期的には確認しない。
- 繋がらない PC を選ぶと黒いウィンドウが出たままになる。`Ctrl+Alt+Shift+Q` で戻る。
- 同じ LAN なら LAN、外なら Tailscale、という自動切り替えは無い。PC を 2 つ登録して選ぶ。
- `sk-send` はまだ常駐の登録（LaunchAgent）をしていない。手で起動する。
- Rust と Blood の書き換えの往復は、ランチャーについては 1 回目（Blood）まで。
