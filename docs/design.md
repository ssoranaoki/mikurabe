# mikurabe 設計書

複数の画像を並べ、ズーム・移動を同期して見比べる Fedora 向けの画像比較ビューアー。Rust＋GTK4＋libadwaita、MIT。

## 状態

- v0.2 ComfyUI 候補選び 完成（2026-12-06、ユーザー確認済み）。rpm 0.2.0
- v0.1 MVP 完成（2026-12-06、ユーザー確認済み）。9単位＋「1枚をじっくり見る」（ダブルクリック／Enter・Esc）。見直しのあと v0.2 へ
- この文書の「案」は設計係が足したもの。ユーザーの合意で確定する

## 目的

- 自分の使い方にぴったり合う画像比較ビューアーを作り、MIT の OSS で公開する
- 似たアプリ Image Compare（GPLv3・Qt）は ComfyUI の候補選びに合わないので、自分で作る
- 機能を足すか迷ったら「作者が使うか？」で決める
- 対象は Fedora のみ

## 感じてほしいこと（ユーザー合意待ち）

- 案:「4枚が1枚の写真のように一緒に動く」

## 使う場面

| # | 場面 | 枚数・サイズ | 要る機能 |
|---|---|---|---|
| 1 | ComfyUI の同じプロンプトからの候補 | 4枚以上・同サイズ | グリッドで並べる、良いものに印、シード・プロンプトを見る |
| 2 | 写真の編集前後 | 2枚・同サイズ | スライダー、点滅 |
| 3 | 拡大・圧縮の仕上がり | 2〜3枚・サイズ違い | 等倍（1:1）、差分、ファイルサイズ |

## 設計の芯

- 倍率と位置は、共通の状態を1つだけ持つ（同期の核）。各画面はこれを読んで描くだけ
- 位置はピクセルでなく「画像に対する割合」で持つ。サイズ違いの画像でも同じ場所がそろう
- 等倍（1:1）表示に切りかえられる

## 共通の表示状態（ViewState）の案

```
ViewState（案）
  mode:    Fit | OneToOne      // 合わせ表示 か 等倍
  zoom:    f64                 // Fit のときの倍率。1.0 = 枠に収まる大きさ
  center:  (f64, f64)          // 画面の中心に来る画像上の点。0.0〜1.0 の割合（左上が 0,0）
```

- 持つのは1つだけ。ズーム・移動の操作はすべてこれを書き換え、全部の画面が描き直す
- 画像ごとに違うもの（ピクセル寸法、ファイル情報）は ViewState に入れず、画像の側に持つ

### 「割合」と「等倍」の両立（案）

- Fit: 各画像を「枠に収まる大きさ × zoom」で描く。サイズ違いでも見かけの大きさと中心の場所がそろう
- OneToOne: 各画像を「画像1ピクセル = 画面1ピクセル」で描く。中心は同じ `center`（割合）を使う
  - 同じ場所を中心に見られるが、大きい画像ほど写る範囲は狭くなる。これは等倍比較の意図どおりと考える
- 移動のドラッグ量（画面ピクセル）は、操作した画面の画像の寸法で割って割合に直し、`center` に足す
- Fit ↔ OneToOne を切りかえても `center` は変えない。見ていた場所がそのまま残る

## 作る順

### v0.1 MVP
- 2〜4分割とグリッド表示
- ズーム・移動の同期（割合で）
- 開き方: ドラッグ＆ドロップ・フォルダ・コマンドライン引数
- ←→で画像を送る
- 等倍（1:1）表示

- 実装単位は下の「v0.1 MVP の実装単位」

### v0.2 ComfyUI 候補選び
- PNG の tEXt からプロンプト・シードを読む
  - 実物で確認（2026-12-06、Comfy Cloud の SaveImage の出力）: `tEXt` に `prompt`（実行したグラフ。API 形式の JSON で、ノード id → {class_type, inputs}）と `workflow`（画面の JSON）の2つ
  - シード・プロンプトは決まった項目ではなく、`prompt` のグラフをたどって探す（例: KSampler の `seed`／`noise_seed`、そこから positive をたどった CLIPTextEncode の `text`。API ノードは `prompt`・`seed` を直接持つ）
- ★・×の印を付ける
- 結果を JSON（ファイル名・印・シード）に書き出す、または別フォルダへ移す
- 作り方・実装単位（5つ）・v0.2 の未決事項は docs/v0.2.md

### v0.3 編集前後
- スライダー比較
- 点滅比較

### v0.4 拡大・圧縮
- 差分表示（GtkGLArea／シェーダ）
- 解像度とファイルサイズの表示

### 後で
- EXIF 比較
- HEIC/RAW

## データを画面の外へ渡す

画面を開かない人・道具（スクリプト、ほかの自分用 UI）が結果を使えるよう、v0.2 の印の結果を機械が読める JSON で出す。

### JSON 書き出しの項目案

```json
{
  "schema": "mikurabe.marks/1",
  "exported_at": "2026-12-05T10:00:00+09:00",
  "folder": "/path/to/candidates",
  "items": [
    {
      "file": "ComfyUI_00012_.png",
      "mark": "star",
      "seed": 123456789,
      "prompt": "...",
      "negative_prompt": "...",
      "width": 1024,
      "height": 1024,
      "file_size_bytes": 1534000,
      "source_keys": ["prompt", "workflow"]
    }
  ]
}
```

- ユーザーの要件は ファイル名・印・シード。それ以外（prompt・寸法・サイズ・schema など）は案
- `mark` は表示用の記号ではなく値で持つ（案: `"star" | "reject" | null`）
- `seed` は数値で持つ。読めなかったときは `null`（空文字にしない）
- `source_keys` はどの tEXt 項目から読んだかの記録（案）。項目名が未確定なので、読めた元を残しておく
- 置き場所は開いたフォルダの `mikurabe-marks.json`（決定）。今の項目案（`updated_at`・`model` など）は docs/v0.2.md

## 技術

| 用途 | 選んだもの | 公式ドキュメント |
|---|---|---|
| 画面 | Rust＋GTK4（gtk4-rs） | https://gtk-rs.org/gtk4-rs/stable/latest/docs/gtk4/ ・ https://gtk-rs.org/gtk4-rs/stable/latest/book/ |
| GNOME の部品 | libadwaita（libadwaita-rs） | https://crates.io/crates/libadwaita |
| 画像の読み込み | image クレート | https://docs.rs/image/latest/image/ |
| PNG のテキスト | png クレート | https://docs.rs/png/latest/png/struct.Info.html |
| EXIF | kamadak-exif | https://docs.rs/kamadak-exif/latest/exif/ |
| 差分表示 | GtkGLArea／シェーダ | https://docs.gtk.org/gtk4/class.GLArea.html |
| 依存のライセンス確認 | cargo-deny | https://embarkstudios.github.io/cargo-deny/ |
| 配布 | 最初 COPR、あとで Flathub。rpm は `scripts/build-rpm.sh` で作る（`mikurabe.spec`＋cargo vendor） | https://docs.pagure.org/copr.copr/ ・ https://docs.flathub.org/ |

- gtk4-rs・libadwaita-rs は、コードを書く前に公式ドキュメントで今の API を確かめる
- png クレート（0.18.1 で確認）では、tEXt は `Info::uncompressed_latin1_text`、zTXt は `compressed_latin1_text`、iTXt は `utf8_text` に入る。ComfyUI がどれで書くかは実物で確かめる
- GtkGLArea はクラス自体は非推奨ではない（4.12 で OpenGL ES 関係の `use-es` だけが非推奨）
- 本体は MIT。Loupe・Image Compare（GPL）のコードは写さず、参考に読むだけ
- cargo-deny で、MIT と合わない依存ライセンスが入っていないか確かめる

## ファイルの分け方（案）

```
src/
  main.rs              起動（adw::Application・HANDLES_OPEN）
  view_state.rs        ViewState と操作・描く位置の計算（GTK なし）        … MVP
  gallery.rs           ファイル一覧・ページ・グリッドの行と列（GTK なし）  … MVP
  app/
    window.rs          ウィンドウの組み立て、操作 → ViewState → 全マス描き直し … MVP
    header.rs          上のバー（←→・題名・枚数・1:1・倍率）               … MVP
  widgets/
    image_canvas/      各マスの絵（gtk::Widget のサブクラス。mod.rs・imp.rs） … MVP
    compare_grid.rs    gtk::Grid にマスを並べる・組みかえる                 … MVP
    thumb_strip.rs     下のサムネイルの帯（gtk::ListView）                  … MVP
  image_source/        読み込み、フォルダの列挙、寸法・ファイルサイズ       … MVP
  layout/              スライダー・点滅                                     … v0.3
  meta/                PNG テキスト（png）、EXIF（kamadak-exif）            … v0.2〜
  marks/               印と JSON 書き出し・フォルダ移動                     … v0.2
  diff/                差分表示（GtkGLArea）                                … v0.4
```

- view_state.rs・gallery.rs は GTK に依存させず、`cargo test` だけで確かめられる形にする
- 部品の選び方の理由は docs/mvp.md

## 見本画像

- 置き場所: `docs/mockups/01〜09-*.png`（2026-12-05 作成。方向を選ぶための見本で、画像の中の文字は正確ではない）
- 作り方: Comfy Cloud のテンプレート `api_openai_gpt_image_2_t2i`（gpt-image-2）、quality `medium`、size `1536x1024`。1枚あたり約10クレジット（見込み）
- 01〜06 は Adwaita の見た目のまま画面の作りを変えた案、07〜09 はテイストを大きく変えた案
- 方向が決まったら、同じモデルの quality `high` で作り直す
- 一覧: `docs/mockups/overview.jpg`
- **決定（2026-12-05）**: ④ 3×3グリッドを土台に、③ 下のサムネイルの帯を組み合わせる
- **見本 OK（2026-12-05）**: `docs/mockups/11-grid-strip-final.png`（quality high）。上のバー（←→・「9 / 24」・3×3・1:1・倍率）、3×3グリッド（左下にファイル名、右上に★／×、×は暗く）、下のサムネイルの帯（いま見ている範囲を青い枠で1つに囲む）
  - 見本の帯の番号飛び・★の位置ずれは画像生成のほころび。実物ではグリッドと帯を同じデータから描く
  - ★／× の印は v0.2 の機能。MVP では印を描く場所だけ考えておく

## v0.1 MVP の実装単位

詳しくは docs/mvp.md（画面の部品・同期の核の持ち方・Cargo の依存・Fedora のパッケージ・確かめた URL）。

1. 空のウィンドウが開く（上のバーだけ）
2. ViewState と描く位置の計算（GTK なし、単体テスト）
3. 引数で渡した画像を 2×2 で Fit 表示
4. ズーム・移動の同期
5. 等倍（1:1）
6. グリッド枚数の切りかえ（1×2・2×2・3×3）
7. ←→ で送る
8. サムネイルの帯
9. D&D・フォルダで開く

- 同期の核は `Rc<RefCell<ViewState>>` を1つ。書きかえは1か所の関数で行い、全マスを `queue_draw()` する（案）
- 依存は gtk4 0.11.5（feature v4_12）・libadwaita 0.9.2（feature v1_5。★ を移す確認ダイアログの adw::AlertDialog のため）。最低は GTK 4.12・libadwaita 1.5 になる

## 入れないもの

- 画像の編集
- 写真の整理・ライブラリ管理
- Fedora 以外への対応（v1 の間）

## 未決事項

MVP の単位に関わるものを先に置く。

1. 「感じてほしいこと」の1行の合意（案:「4枚が1枚の写真のように一緒に動く」）… 単位4の確かめ方に使う
2. docs/mvp.md の実装単位（9つ）と順番の合意
3. ~~←→ で送る量~~ → 決定（2026-12-06）: 1ページ（マスの数）ずつ。枚数を切りかえたときは今の先頭の画像のまま
4. ~~副題の意味~~ → 決定（2026-12-06）: 範囲／全体「10–18 / 24」（1枚なら「24 / 24」）
5. 倍率ラベル「400%」の意味 … 単位4 では仮に「Fit を 100% とした %」、1:1 中は「1:1」と出している（実機で使って決める）
6. ~~ホイールの役目~~ → 決定（2026-12-05）: ホイールだけでズーム、ドラッグで移動、ピンチでズーム、0 で Fit
7. ~~HiDPI の等倍~~ → 決定（2026-12-05）: 画像1ピクセル＝画面の物理ピクセル1つ（分数スケールも surface.scale() で対応）
8. 等倍でサイズ違いの画像を並べたときの、移動量の基準にする画像（操作した画面か、1枚目か）… 単位4・5
9. グリッドの選択肢と最大枚数（見本の 1×2・2×2・3×3 で足りるか。2×1・1×3 などは要るか）。開いたときの既定の枚数 … 単位6
10. ~~端の扱い~~ → 決定（2026-12-06）: 止まる。端では ← / → を押せない見た目にする
11. ~~フォルダの拡張子と並び順~~ → 決定（2026-12-06）: GTK で開ける画像の拡張子（png・jpg・webp・gif・bmp・tif・avif・jxl など）、サブフォルダは見ない、自然順（2 < 10）
12. ~~開く手段~~ → 決定（2026-12-06）: D&D・引数・Ctrl+O（ファイル）・Ctrl+Shift+O（フォルダ）。「開く」ボタンは足さない
13. ~~最低バージョン~~ → 決定（2026-12-06）: GTK 4.12・libadwaita 1.5（AlertDialog のため 1.4 から上げた。Fedora 44・45 で動く）
14. ~~tEXt の項目名~~ → 確認済み（2026-12-06）: `prompt`（API 形式のグラフ）と `workflow`。シード・プロンプトは `prompt` のグラフをたどって探す。KSampler（SDXL テンプレート）の実物でもシード・プロンプト・ネガティブ・モデル名が読めた（docs/samples/ksampler）
15. ~~JSON の置き場所・ファイル名~~ → 決定（2026-12-06）: 開いたフォルダの `mikurabe-marks.json` に、印を変えるたび自動保存。項目は docs/v0.2.md（未決あり）
16. ~~移し先~~ → 決定（2026-12-06）: ★ を `starred/` へ、メニューから選んだときだけ移す。同名の扱いなどは docs/v0.2.md の未決事項
17. 見本画像の PNG（約22MB）を git に入れるか、JPEG に縮めるか
