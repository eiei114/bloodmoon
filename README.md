# sakusaku-stream

Mac の画面を Linux（Omarchy）へ低遅延で映す実験用の送受信ペア。「Rust と Blood のあいだでリライトを往復させると最適化が進む」という手法を、画面ストリーミングで試した記録。

実験用。映像のみで、キーボード・マウスの入力転送と音声は無い。常用には Sunshine + Moonlight を使う。

## 構成

| 場所 | 中身 |
|---|---|
| `shim/` | C / Objective-C の OS 連携部。全バージョンが同じものをリンクする。Mac は画面取得（ScreenCaptureKit）と HEVC エンコード（VideoToolbox）、Linux は HEVC デコード（VAAPI）と SDL3 のウィンドウ、共通で暗号（Monocypher の XChaCha20-Poly1305） |
| `rust-v1/` | 最初の Rust 版（送信 `sk-send`、受信 `sk-view`） |
| `blood/` | rust-v1 からの Blood 移植 |
| `rust-v2/` | Blood 版から Rust へ戻した版 |
| `bench/` | 遅延計測。Mac 画面の小さなパネルを明暗反転させ、Omarchy 側のウィンドウに映るまでを測る |
| `PROTOCOL.md` | 通信の形式 |

言語側（Rust / Blood）が持つのは、UDP の送受信、パケット分割と組み立て、暗号化の呼び出し、キーフレーム要求、統計だけ。

## 結果（2026-12-27、Wi-Fi の同一 LAN、1280x832・60fps）

| | 画面の変化が映るまで | 画面表示から受信側の描画呼び出しまで | 言語側の処理（受信） | 言語側の処理（送信） |
|---|---|---|---|---|
| rust-v1 | 51.3〜53.4 ms | 約 11.9 ms | 16〜18 µs/フレーム | 150〜630 µs/フレーム |
| blood | 52.1〜52.9 ms | 約 11.8 ms | 15〜17 µs/フレーム | 330〜580 µs/フレーム |
| rust-v2 | 52.3〜52.9 ms | 約 11.9 ms | 17〜18 µs/フレーム | 540〜610 µs/フレーム |
| Moonlight + Sunshine | 41.1〜50.7 ms | — | — | — |

- 1 列目は計測側の固定の遅れ（画面取得で 1 フレーム強）を含む。差だけを見る。各 1 回 約 95 サンプル、3 バージョンは 2 回ずつ（rust-v1 は 4 回）。
- 3 バージョンの差は計測のばらつきの内側で、言語を替えても遅延は変わらなかった。
- 送信側の「言語側の処理」はほぼ全部が `sendto` で、16 ms ぶりに送る最初の 1 パケットが遅い（連続送信なら 14 µs/パケット、間を空けると 4 パケットで約 420 µs）。OS 側の事情で、言語では縮まない。
- Moonlight + Sunshine より 5〜7 ms 遅い。原因は共有の shim 側で、エンコードが約 6 ms（Sunshine の自己申告は約 4 ms）、デコードと画面への転送が約 1.8 ms（Moonlight は 0.25 ms）。
- 編集後の再ビルドは Rust（LTO 有り）2.2 秒、Blood 0.4 秒。行数は Rust 283 行、Blood 414 行（Blood は 1 文 1 行で書く箇所が多い）。

## ビルドと実行

鍵は両方のマシンの `~/.config/sakusaku/key`（16 進 64 文字、権限 600）に同じものを置く。

    make                                            # shim（Mac / Linux 共通）
    (cd rust-v1 && cargo build --release --bin sk-send)     # Mac
    (cd rust-v1 && cargo build --release --bin sk-view)     # Linux

    ./rust-v1/sk-send                               # Mac。UDP 47810 で待つ
    ./rust-v1/sk-view --host <MacのIP>:47810        # Linux

Blood 版は `blood/vendor/lib/` に `build/libskshim.a` をコピーしてから:

    (cd blood && blood build sakusaku.send.main --release -o bin/sk-send)   # Mac
    (cd blood && blood build sakusaku.view.main --release -o bin/sk-view)   # Linux

Linux に clang が無い場合は `BLOOD_CC=tools/blood-cc-zig.sh`（zig 同梱の clang でコンパイルし、gcc でリンクする）。スクリプト内の zig のパスは環境に合わせる。

計測:

    ./bench/run.sh <名前> sakusaku rust-v1
    ./bench/run.sh <名前> moonlight --no-vsync

`bench/run.sh` は ssh の `omarchy` ホストと `~/Projects/sakusaku-stream` を前提にしている。

## エンコーダの調整メモ

VideoToolbox の HEVC は、セッションに伝えたフレームレートに合わせて自分のペースを決める。60fps のストリームでも速いタイムラインを伝えると 1 フレームの処理が短くなった（定常状態で 2 倍 8.0 ms、4 倍 6.8 ms、8 倍 6.0 ms）。低遅延レート制御は逆に遅かった（約 9.5 ms）。`SK_VT_TL` `SK_VT_LLRC` などの環境変数で切り替えられる（`shim/mac/sk_cap.m`）。
