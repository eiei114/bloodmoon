# sakusaku-stream

Mac の画面を Linux（Omarchy）へ映して操作する、自作の送受信ペアとランチャー。Sunshine + Moonlight の代わりを自分で作る実験で、画面構成は Moonlight に寄せている。

映像とキーボード・マウスが通る。音声、ゲームパッド、PIN ペアリングは無い（接続の許可は事前共有鍵）。

![PC 一覧](docs/ui-computers.png)

## 構成

| 場所 | 中身 |
|---|---|
| `shim/` | C / Objective-C。Mac は画面取得・HEVC エンコード・入力の注入。共通で暗号、ホストの死活確認、プロセスの引き継ぎ（`shim/linux/` は最初の言語比較だけが使う） |
| `core/` | Rust。`sk-send`（Mac 側の常駐）、`sk-view`（Linux 側の配信ウィンドウ。ウィンドウ・入力・デコード・描画は `src/glue_linux.rs`）、`sk-probe`（窓を出さない確認用） |
| `view-blood/` | 配信ウィンドウの Blood 版（`sk-view` と同じ動き。連携部も Blood） |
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
| sk-view で配信中（画面が動いている時） | 5.3% | 43 MB |

画面の変化が映るまでの時間は Moonlight + Sunshine より 3 ms ほど長い（52〜54 ms 対 50 ms、計測側の固定の遅れを含み、回ごとに ±3 ms 揺れる）。内訳はエンコードが 5〜6.5 ms、通信が 3 ms 前後、デコードと描画が約 1.1 ms。

## 配信ウィンドウの書き換えの往復（2026-12-27）

Linux 側の配信ウィンドウ（ウィンドウ、入力の取得、デコード、描画、通信）を C → Rust → Blood → Rust の順に書き直した。

| 回 | 版 | この回で入ったもの |
|---|---|---|
| 0 | C の連携部 + Rust | 出発点。デコードした映像を毎フレーム、メモリに読み戻してから描画用に送り直していた |
| 1 | Rust（`core/src/glue_linux.rs`） | VAAPI のサーフェスを dmabuf のまま OpenGL に渡す。ヘッダー由来の定数はビルド時に `tools/gen-ffi.c` が出力する |
| 2 | Blood（`view-blood/`） | 通信スレッドをやめ、1 本のスレッドがソケットとウィンドウを同時に待つ形にした。デコードから描画までスレッド間の受け渡しが無い |
| 3 | Rust | 2 回目の 1 スレッドの形を持ち帰った |

同じ映像を流し、交互に 3 回ずつ測った結果（Omarchy、1280x832・60fps）:

| | CPU（1 コア比） | メモリ（PSS） | デコード | デコード完了から表示完了まで |
|---|---|---|---|---|
| 0 回目（C） | 10.8% | 61 MB | 1.65 ms | —（描画だけで 0.45 ms） |
| 1 回目（Rust、2 スレッド） | 5.4〜5.6% | 43〜44 MB | 0.92 ms | 0.45 ms |
| 2 回目（Blood、1 スレッド） | 5.2〜5.6% | 43 MB | 0.89 ms | 0.29 ms |
| 3 回目（Rust、1 スレッド） | 5.2〜5.5% | 42〜44 MB | 0.89 ms | 0.29 ms |

- 軽くなったのは 1 回目（映像の渡し方）で、言語の差ではない。1 回目の Rust 版でも `SK_NO_ZERO_COPY=1` でメモリ経由に戻すと 11.3%・61 MB・1.70 ms になり、C 版と並ぶ。
- 2 回目で 0.15 ms 縮み、3 回目で Rust にも移った。Rust 版と Blood 版は、重さも速さも測定の揺れの内側で同じ。
- 実行ファイルは Rust 553 KB、Blood 523 KB。1 行変えてビルドし直すのは Rust 3.2 秒、Blood 0.4 秒。行数は Rust 682、Blood 977（通信の枠組み 133 行を含む）。
- ランチャーが既定で起動するのは Rust 版（`core/sk-view`）。ホスト名を引けるのが Rust 版だけのため。Blood 版は `SAKUSAKU_VIEW=…/view-blood/bin/sk-view` で切り替えられる（アドレスは数字のみ）。ビルドは `tools/build-view-blood.sh`。

Mac 側（`shim/mac/`）は C / Objective-C のまま。直したのは 1 点で、画面取得の最小間隔をフレーム間隔ちょうどから 0.9 倍にした。ちょうどだと 60fps のうち 2〜3 枚が毎秒抑止されて 57.8fps になっていた（抑止されたフレームは画面の 1 更新ぶん遅れて届く）。

試して効果が無かったもの:

- エンコーダの指定（ハードウェア必須、データレート上限）: 3 回ずつで平均 5.4 ms 対 5.5 ms。エンコードは 5〜6.5 ms の間で回ごとに揺れる。
- 通信の優先度の印（`SK_QOS=1`）: 63.1 ms 対 63.1 ms。混んでいない LAN では変わらないので、既定は無効。
- 高解像度描画をやめる（`SK_NO_HIDPI=1`）: 52.8 ms 対 54.9 ms（2 回ずつ、ばらつきの内側）。文字がぼやけるので既定は高解像度のまま。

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
