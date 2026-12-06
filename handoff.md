# handoff

## 現在の状況
- CLAUDE.md・handoff.md・docs/design.md を置いた（設計の中身は docs/design.md）
- コードはまだ無い。見本画像の合意待ち

## 次にやること
1. MVP の画面（4枚グリッドで同期ズームしている様子）の見本画像を Comfy Cloud で作る
   - パターン数は 9 に決まった（2026-12-05）
   - 2026-12-05 に9枚を生成し、docs/mockups/ に保存した（設定は docs/design.md「見本画像」。一覧は overview.jpg）
   - 方向は「④ 3×3グリッド＋③ 下のサムネイルの帯」に決定し、見本 docs/mockups/11-grid-strip-final.png で OK が出た（2026-12-05）
   - MVP の実装単位（9つ）を docs/mvp.md に書いた（設計係、2026-12-05）
   - 単位1「空のウィンドウ」: ユーザー確認 OK（▶ の起動コマンドは cargo run）
   - 単位2「ViewState と描く位置の計算」: src/view_state.rs、テスト11本が通る（2026-12-05）
     - 実装係の案: zoom 0.25〜128（Fit=1.0）、center は 0〜1 に収める、scale_factor は引数（HiDPI 未決）
     - 案4（要確認・単位5の前）: 1:1 中にズームすると、今の見かけの大きさから Fit に切りかえて続ける
   - 単位3「引数の画像を 2×2 で Fit 表示」: src/image_canvas.rs（自作ウィジェット）＋ window.rs、build・clippy・test 通過（2026-12-05）。ユーザー確認待ち
     - 確認コマンド: cargo run -- docs/mockups/01-dark-fullscreen.png docs/mockups/04-3x3-grid.png docs/mockups/overview.jpg docs/mockups/11-grid-strip-final.png
     - 5枚以上は先頭4枚だけ（「9 / 24」の形は単位7で決める）
   - 単位3: ユーザー確認 OK
   - 単位4「ズーム・移動の同期」: src/sync.rs（ViewSync・update_view）＋ src/input.rs（GTK なしの計算、テスト5本）。build・clippy・test（16本）通過（2026-12-05）。ユーザー確認待ち
     - 決定: ホイールだけでズーム、ドラッグで移動、ピンチでズーム、0 で Fit
     - 案: 1刻み 1.2 倍、タッチパッド 30px で1刻み、倍率表示は Fit=100% の %（1:1 中は「1:1」）
     - 未決: + − キーも足すか（mvp.md には + − 0 とある）
   - 単位4: ユーザー確認 OK
   - 単位5「等倍（1:1）」: 1:1 トグル・「1」キー、物理ピクセルで等倍、ピクセルが大きく見えるときは Nearest。build・clippy・test（21本）通過（2026-12-05）。ユーザー確認待ち
     - ▶ のコマンドは確認用に画像4枚つきの cargo run -- … にしてある（単位9 で cargo run に戻す）
   - 単位5: ユーザー確認 OK
   - 単位6「グリッド枚数の切りかえ」: src/layout.rs（GTK なし、テスト6本）＋ window.rs の Gallery。build・clippy・test（27本）通過（2026-12-06）。ユーザー確認待ち
     - 決定: 選択肢 1×2・1×3・2×2・3×3、既定は枚数で自動（1〜2→1×2、3→1×3、4→2×2、5以上→3×3）
     - 案: 副題「4 枚」／一部表示なら「4 / 6 枚」（単位7で正式に決める）
   - 単位6: ユーザー確認 OK
   - 単位7「←→で送る」: src/gallery.rs（Pager、GTK なし、テスト8本）＋ window.rs（Gallery→Board に改名）。build・clippy・test（33本）通過（2026-12-06）。ユーザー確認待ち
     - 決定: 1ページずつ、副題「10–18 / 24」、端で止まる
     - 案: 枚数の切りかえは今の先頭のまま（10–18 → 2×2 で 10–13）、PageUp/PageDown でも送る
   - 単位7: ユーザー確認 OK
   - 単位8「サムネイルの帯」: src/thumbnails.rs（横の ListView、見えた項目から縮小して読む）＋ gallery.rs（jump_to・枠の部分・スクロール量、テスト）。build・clippy・test（39本）通過（2026-12-06）。ユーザー確認待ち
     - 案: 帯の高さ 128px・絵 120×90、青い枠は各項目の枠をつなげて1つに見せる、クリックでその絵を先頭に（ページ内なら何もしない）、1枚以下なら帯なし
     - 気になる点: 画像の読み込みは窓のスレッド（大きい画像が多いと少し止まるかも）
   - 単位8: ユーザー確認 OK
   - 単位9「D&D・フォルダで開く」: src/source.rs（一覧の組み立て・自然順、テスト9本）＋ window.rs の Viewer（窓はそのまま中身を入れかえ）。build・clippy・test（48本）通過（2026-12-06）。ユーザー確認待ち
     - Ctrl+O はファイル、Ctrl+Shift+O はフォルダ（FileDialog は両方を1つの窓で選べないため）
     - ▶ は cargo run に戻した
   - 単位9 の不具合（D&D などが無反応）: Viewer がすぐ消えていた。connect_close_request で保持して直した（2026-12-06）
   - 追加「1枚をじっくり見る」: マスをダブルクリック／Enter でその1枚だけ、ダブルクリック／Esc で戻る。Layout::Single、戻り先は Pager が覚える。test 55本通過（2026-12-06）。ユーザー確認待ち
   - 1枚表示と D&D: ユーザー確認 OK → **v0.1 MVP 完成（2026-12-06）**
   - リリース（2026-12-06）: rpm の材料を作った（mikurabe.spec、scripts/build-rpm.sh、data/ の desktop・metainfo・アイコン）。desktop-file-validate・appstreamcli は通過。2026-12-06 にユーザーが rpm を作って dnf で入れ、アプリ一覧から起動できた（v0.1.0 リリース）。作り直しは ▶ に scripts/build-rpm.sh を入れて押す
     - Dots 連携は専用の仕組みを作らず「mikurabe <パス>」を呼ぶだけ（Dots は窓口。どのプロジェクトの画像も開ける）
     - metainfo の URL は https://github.com/ssoranaoki/mikurabe を仮置き。COPR に出す前に vendor のライセンス表記を足す
   - v0.2 ComfyUI 候補選びに着手（2026-12-06）
     - 決定: 情報は i キーで開け閉めする右の欄、印は mikurabe-marks.json に自動保存、★ の移動はメニューから手動
     - docs/v0.2.md（設計係）: 実装単位5つ（メタデータ読み → 情報欄 → 印の JSON → 印を付ける → starred/ へ移す）と未決事項9つ
     - 情報欄の見本は見本②を元に作らない（決定）
     - 単位1「メタデータを読む」: src/meta.rs（PNG テキスト）＋ src/comfy.rs（グラフをたどる）＋ examples/meta.rs。test 77本通過。依存 png 0.18.1・serde_json 1.0.154（MIT/Apache）（2026-12-06）
       - Comfy Cloud の API ノードの出力に加え、KSampler 系も実物で確認済み（docs/samples/ksampler の3枚、SDXL・seed 1001〜1003、2026-12-06）
     - 単位2「右の情報欄（i キー）」: src/info_panel.rs（OverlaySplitView）＋ src/info_text.rs（テスト）＋ window.rs（対象マスの枠・別スレッドで読む）。test 81本通過（2026-12-06）。ユーザー確認待ち
       - window.rs が 870 行。単位4で分割を考える
     - 単位2: ユーザー確認 OK
     - 単位3「印のデータと JSON」: src/marks.rs（GTK なし、テスト14本）＋ examples/marks.rs。test 95本通過（2026-12-06）
       - 案: 印が0になったら JSON を消す、marked_at を足す、時刻は UTC（Z）、読めない項目は unparsed で書き戻す
       - marks.rs が 798 行（テスト約280行）。単位4・5で足すなら分ける
     - 単位4「印を付ける」: s で★・x で×（もう一度で外す）、マス・帯・情報欄に印、開き直すと復元、壊れた JSON は Toast。window.rs を viewer/board/shortcuts/style に分割。test 103本通過（2026-12-06）。ユーザー確認待ち
     - 単位4: ユーザー確認 OK
     - 単位5「★ を starred/ へ移す」: src/starred.rs（GTK なし、テスト9本）＋ starred_ui.rs（AlertDialog）、主メニュー追加、libadwaita feature を v1_5 に。同名は移さず知らせる（決定）。test 113本通過（2026-12-06）。ユーザー確認待ち
       - 試すときは scratch/ に写して開く（.gitignore 済み）
     - 単位5: ユーザー確認 OK → **v0.2 完成（2026-12-06）**。版を 0.2.0 に上げた（Cargo.toml・spec・metainfo）
     - 次: rpm 0.2.0 を作って入れる → 次の方針（v0.3 編集前後／しばらく使う）をユーザーが選ぶ見直し（未決事項・帯の読み込みを別スレッドにするか）→ v0.2 ComfyUI 候補選び
   - 単位4・5・7 の前に決めること: ←→で送る量、副題「9 / 24」の意味、倍率表示の意味、ホイールの役目、HiDPI の等倍、最低バージョン（design.md の未決事項）
   - ビルドに gtk4-devel・libadwaita-devel が要る（2026-12-05 時点で未導入。ユーザーが sudo dnf で入れる）
   - PNG は合計約22MB。git に入れるか（JPEG に縮めるか）は未決なので、まだコミットしていない
   - 元の画像は Comfy Cloud の get_output に下の job_id を渡せば取り直せる:
     01 912c6c56-bd4f-4ac6-adf8-781e37b4b898 / 02 7f76e6b4-e78b-40f0-94ff-91ba3c7e8cb0 / 03 be2537f8-3605-4e47-8c2d-8d966ae4a996
     04 9bfe071a-fa15-4902-957f-ca25a21977bf / 05 71db3b72-23cd-46b4-92f6-fb52f1ff4c74 / 06 81d6ecb4-20f1-4b85-b46b-5441fb5fb96c
     07 f3565ae0-72e4-4e28-aff2-848080f14081 / 08 d879afd6-a1ec-48a5-a53e-a1297c1a6989 / 09 422a2677-41f8-40b5-8865-20741f60a30d
   - 9案（どれも4枚が同じ場所・同じ倍率で拡大している様子）:
     - Adwaita のまま画面の作りを変える6案: ①暗い全画面＋ヘッダーバーだけ ②右に情報の欄（シード・プロンプト・★×）
       ③下にサムネイルの帯 ④3×3の9枚グリッド ⑤明るいテーマ2×2＋拡大位置の小さな地図 ⑥左にフォルダ一覧＋右に比較
     - テイストを大きく変える3案（好みを見るため。実装では Adwaita に寄せる）: ⑦暗室・フィルム風 ⑧和紙・木の温もり風 ⑨近未来の計器盤風
2. 見本に OK が出たら、v0.1 MVP を1機能ずつ実装する

## 保留中の判断
- 「感じてほしいこと」の1行（案:「4枚が1枚の写真のように一緒に動く」）
- docs/design.md の「未決事項」一覧
