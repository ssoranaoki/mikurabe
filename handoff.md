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
   - 次: 単位4の確認 OK → 単位5「等倍（1:1）」（案4: 1:1 中のズームの動きを実機で確かめる）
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
