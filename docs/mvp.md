# v0.1 MVP の実装単位

設計書（docs/design.md）の「v0.1 MVP」を、1回の実装で終わる単位に分けたもの。
画面は見本 11-grid-strip-final（合意済み。画像は 2026-12-06 に消した。中身は design.md の「見本画像」）に合わせる。この文書の中身は設計係の案で、ユーザーの合意で確定する。

- API は 2026-12-05 に docs.rs の最新（gtk4 0.11.5・libadwaita 0.9.2・gdk4 0.11.5・gio 0.22.11）で確かめた。URL は末尾の「確かめた URL」
- 作る前に、実装係はもう一度 docs.rs で確かめる（版が上がっていることがある）

## 画面の部品

```
adw::Application（HANDLES_OPEN）
└ adw::ApplicationWindow
  └ adw::ToolbarView
    ├ top bar:    adw::HeaderBar
    │   ├ start:  gtk::Button ←  gtk::Button →
    │   ├ title:  adw::WindowTitle（"mikurabe" ／ "9 / 24"）
    │   └ end:    gtk::DropDown（1×2・2×2・3×3） gtk::ToggleButton（1:1） gtk::MenuButton（"400%"）
    ├ content:    gtk::Grid（行・列とも homogeneous）
    │   └ 各マス: gtk::Overlay
    │       ├ child:   ImageCanvas（自作。gtk::Widget のサブクラス、snapshot で描く）
    │       ├ overlay: gtk::Label（左下にファイル名）
    │       └ overlay: 印（★／×）の場所。v0.2 で足す
    │   （画像が無いときは content を adw::StatusPage に差しかえる）
    └ bottom bar: gtk::ScrolledWindow（横）＋ gtk::ListView（横向き）＝サムネイルの帯
```

| 部品 | 選んだもの | 理由 | 選ばなかった案と理由 |
|---|---|---|---|
| 窓の骨組み | adw::ApplicationWindow＋adw::ToolbarView | 上のバーと下の帯を top bar／bottom bar に置ける。GNOME の標準の形 | gtk::Box を縦に積む: 帯をバーとして扱えず、見た目を自分で合わせる手間が増える |
| 上のバー | adw::HeaderBar＋adw::WindowTitle | 見本の「題名＋小さな副題」がそのまま `WindowTitle::new(title, subtitle)` になる | gtk::Label を2つ縦に並べる: WindowTitle と同じことを手で作るだけ |
| グリッド枚数 | gtk::DropDown::from_strings | 決まった選択肢から1つ選ぶ部品で、見本の「3×3 ▾」と同じ形 | ボタンを横に並べる: 選択肢が増えるとバーが狭くなる |
| 1:1 | gtk::ToggleButton | Fit／OneToOne の2つの状態をそのまま表せる | 普通のボタン: いまどちらかが見えない |
| 倍率 | gtk::MenuButton（ラベルに倍率、押すと 25%〜800%・Fit の一覧） | 「237%」のような一覧に無い値もラベルに出せる | gtk::DropDown: 選択肢の中の値しか表示できない |
| 各マスの絵 | 自作 ImageCanvas（snapshot で `append_scaled_texture`） | 倍率と中心を ViewState から計算して描ける。拡大しても荒れ方を ScalingFilter で選べる | gtk::Picture: 倍率・表示位置を指定する手段が無い（docs.rs で確認）。gtk::ScrolledWindow＋Picture: 位置がピクセルのスクロール量になり、割合での同期とずれる。各マスにスクロールバーが出る。gtk::GLArea: MVP には重い。v0.4 の差分で使う |
| ファイル名・印 | gtk::Overlay に gtk::Label を重ねる | 文字は GTK に任せ、ImageCanvas は絵だけ描く。v0.2 の★／×も重ねるだけで足せる | ImageCanvas の中で文字を描く: Pango を自分で扱う手間が増え、読み上げ（アクセシビリティ）も効かない |
| グリッド | gtk::Grid（homogeneous） | 1×2・2×2・3×3 を attach／remove で組みかえられる。マスが同じ大きさになる | gtk::GridView: たくさんの項目を流す部品で、9マス固定の比較には合わない。マスの使い回しで ImageCanvas の状態が入れかわる |
| サムネイルの帯 | gtk::ListView（横向き）＋gtk::StringList（パスを入れる）＋gtk::SignalListItemFactory | 見えている分だけ部品を作るので、何百枚のフォルダでも重くならない。サムネイルの読み込みも見えた分だけにできる | gtk::ScrolledWindow＋gtk::Box: 全部の部品を最初に作る。数十枚なら簡単だが、ComfyUI の大量の候補で重くなる |
| 空のとき | adw::StatusPage | 「ここに画像をドロップ」の案内を標準の見た目で出せる | 何も出さない: 開き方が分からない |

- 帯の「いま見ている範囲を青い枠で1つに囲む」は、範囲に入る項目に CSS のクラス（最初・途中・最後）を付け、枠をつなげて1つに見せる（案）。ListView は部品を使い回すので、範囲が変わったら見えている項目を付け直す
- 窓の最小化・最大化・閉じるは HeaderBar の標準のまま（見本どおり右端）

## 同期の核（ViewState をどう持つか）

- `view_state.rs` は GTK を使わない。`ViewState`（mode・zoom・center）と、次の純粋な関数を持つ
  - `zoom_at(factor, 指した点, マスの大きさ, 画像の寸法)` … 指した点の下の画像の場所が動かないように zoom と center を変える
  - `pan(dx, dy, 画像の表示の大きさ)` … 画面のピクセルを割合に直して center に足す
  - `set_mode(Fit | OneToOne)` … center は変えない（設計書のとおり）
  - `dest_rect(&ViewState, マスの大きさ, 画像の寸法) -> 矩形` … マスのどこに画像を描くか。ImageCanvas はこれを呼んで描くだけ
- `gallery.rs` も GTK を使わない。ファイルの一覧・いまのページの先頭・グリッドの行と列を持ち、次へ／前へ・副題の文字・帯の枠の範囲を出す
- 共有は `Rc<RefCell<ViewState>>` を1つ。ウィンドウが持ち、各 ImageCanvas は clone を持って snapshot で読むだけ
- 書きかえは1か所の関数（例: `window.update_view(|vs| vs.pan(..))`）にまとめる。中で borrow_mut → 変更 → borrow を手放す → 全マスの `queue_draw()` と倍率ラベルの更新、の順
  - borrow を持ったまま GTK を呼ばない（snapshot の中の borrow とぶつかって panic するのを避ける）
- 操作: ホイール＝カーソルの位置を中心にズーム、ドラッグ＝移動（gtk::GestureDrag）、ピンチ＝ズーム（gtk::GestureZoom）、キーボードの + − 0 と ←→（gtk::ShortcutController）。どのマスで操作しても同じ ViewState を書きかえる
- 拡大の描き方: 画像1ピクセルが画面で1ピクセルより大きいときは `ScalingFilter::Nearest`（ピクセルがそのまま見える）、小さいときは `Trilinear`（案）

選ばなかった案:
- GObject のプロパティ（glib::Properties）で ViewState を持つ: 変更通知は自動になるが、ViewState が glib に依存し、GTK なしの単体テストが書きにくい。値は3つだけで、通知先は全マスと決まっている
- 変更を購読するコールバックの仕組みを自作する: 通知先が「全マスの描き直し＋ラベル」だけなので、1か所の関数で足りる。v0.3 でスライダーなど通知先が増えたら考える
- マスごとに ViewState を持ち、1つが変わったら他へコピーする: 「共通の状態を1つだけ持つ」という設計の芯に反する

## 実装単位

1単位ごとにユーザーが動かして確かめ、OK が出たらコミットして次へ進む。

### 1. 空のウィンドウが開く
- 作るもの: `cargo new`、依存の追加、adw::ApplicationWindow＋ToolbarView＋HeaderBar＋WindowTitle（"mikurabe"）。上のバーの部品は置くだけで動かない
- 確かめ方: ▶ で起動し、見本と同じ並びの上のバーが出る。閉じるで終わる
- テスト: `cargo build`・`cargo clippy` が通る

### 2. ViewState と描く位置の計算（GTK なし）
- 作るもの: `view_state.rs`（ViewState・zoom_at・pan・set_mode・dest_rect）
- 確かめ方: `cargo test` の結果を見る（画面は変わらない）
- テスト: サイズ違いの画像（1024×1024 と 512×512）で同じ center がマスの同じ場所に来る／zoom_at で指した点が動かない／Fit↔OneToOne で center が変わらない／OneToOne で画像1ピクセルがマス1ピクセルになる

### 3. 引数で渡した画像を 2×2 で Fit 表示
- 作るもの: ImageCanvas（snapshot で描く）、gtk::Grid に 2×2 で並べる、gtk::Overlay でファイル名、HANDLES_OPEN と connect_open で引数を受ける。読み込みは `gdk::Texture::from_filename`
- 確かめ方: `mikurabe a.png b.png c.png d.png` で4枚が枠に収まって並び、左下にファイル名が出る。窓の大きさを変えても収まったまま
- テスト: 単位2のテストが通ったまま（描く位置の計算は単位2で済んでいる）

### 4. ズーム・移動の同期
- 作るもの: ホイール・ドラッグ・ピンチ・キーボード（+ − 0）、update_view、倍率ラベル
- 確かめ方: どのマスでズーム・ドラッグしても4枚が同じ場所・同じ倍率で動く（感じてほしいこと:「1枚の写真のように一緒に動く」）。サイズ違いの同じ絵（片方を縮小したもの）でも同じ場所がそろう。0 で Fit に戻る
- テスト: ホイールの量→factor、ドラッグ量→割合の変換を純粋な関数にしてテストする

### 5. 等倍（1:1）
- 作るもの: 1:1 の ToggleButton とキー（例: 1）、拡大時の ScalingFilter の切りかえ
- 確かめ方: 1:1 を押すと見ていた場所のまま等倍になり、拡大するとピクセルの角が見える。もう一度押すと Fit に戻り、見ていた場所が残る
- テスト: set_mode の往復で center が変わらない（単位2に足す）

### 6. グリッド枚数の切りかえ（1×2・2×2・3×3）
- 作るもの: `gallery.rs`（ファイル一覧・行と列・ページの先頭）、DropDown、Grid の組みかえ
- 確かめ方: 9枚渡して 3×3 にすると9枚、1×2 にすると2枚になる。切りかえてもズームと位置はそのまま
- テスト: 行と列からマスの数、ページの範囲が正しい／枚数がマスより少ないとき空きマスになる

### 7. ←→ で送る
- 作るもの: ←→ ボタンとキー、副題（"9 / 24" の形）
- 確かめ方: 24枚渡して 3×3 で → を押すと次の9枚に変わり、副題が変わる。端では止まる（または回る）。送ってもズームと位置はそのまま
- テスト: 次へ／前へ・端の扱い・副題の文字

### 8. サムネイルの帯
- 作るもの: ListView（横）、いま見ている範囲の枠、押すとそのページへ飛ぶ、サムネイルの縮小（見えた分だけ）
- 確かめ方: 下に全部の画像の小さな絵と番号が並び、いまのページが青い枠で1つに囲まれる。→ で枠も動き、帯もついてくる（`ListView::scroll_to`）。帯の絵を押すとそのページへ飛ぶ
- テスト: 帯の位置→ページ、ページ→枠の範囲（gallery.rs）

### 9. D&D・フォルダで開く
- 作るもの: gtk::DropTarget（gdk::FileList）、gtk::FileDialog（select_folder・open_multiple。見本に無い「開く」ボタンを足すか、Ctrl+O だけにするかは未決）、引数にフォルダも受ける、空のときの adw::StatusPage、フォルダの中の画像を拡張子で選んで並べる
- 確かめ方: ファイル・フォルダを窓に落とすと並ぶ。何も開いていないときは案内が出る
- テスト: フォルダ列挙の絞り込み（拡張子）と並び順（一時フォルダを作ってテスト）

- 単位3の時点で絵の読み込みが遅いと感じたら、読み込みを別スレッドへ移す単位を足す（いまは同期で読む）
- cargo-deny は単位1か9の後で入れる（どちらにするかは実装係の判断でよい）

## Cargo の依存（2026-12-05 時点の最新）

| クレート | 版 | 名前の付け方・feature |
|---|---|---|
| gtk4 | 0.11.5 | `cargo add gtk4 --rename gtk --features v4_12` |
| libadwaita | 0.9.2 | `cargo add libadwaita --rename adw --features v1_4` |

- gdk・gio・glib・gsk・graphene は gtk4 が再公開している（`gtk::gdk` など）ので、別に足さない
- gtk4 と libadwaita は組で上げる（libadwaita 0.9 は gtk4 0.11 に依存）
- feature の理由: `v4_10` は FileDialog・`append_scaled_texture`、`v4_12` は `ListView::scroll_to`、`v1_4` は ToolbarView に要る
- image クレート（0.25.10）は MVP では入れない（読み込みは gdk::Texture に任せる）。サムネイルの縮小が gdk だけで重いと分かったら足す
- `gdk::Texture::for_pixbuf` は GTK 4.20 で非推奨。gdk-pixbuf は使わない
- gtk4 0.11 の最低の Rust は 1.83。Fedora 45 の rust は 1.100.0

## ビルドに要る Fedora のパッケージ

- `sudo dnf install gtk4-devel libadwaita-devel gcc`（ユーザーが入れる）
  - gtk-rs の本の Linux の手順は、ほかに meson・desktop-file-utils なども入れる。MVP の `cargo build` には上の3つで足りる見込み（未確認。足りなければ足す）
- Fedora 45: gtk4-devel 4.24.2、libadwaita-devel 1.10.0。Fedora 44: 4.22.5、1.9.4。feature の v4_12・v1_4 はどちらでも足りる

## 確かめた URL

- https://docs.rs/crate/gtk4/latest ・ https://docs.rs/crate/libadwaita/latest ・ https://docs.rs/crate/libadwaita/latest/features
- https://docs.rs/libadwaita/latest/libadwaita/struct.ApplicationWindow.html （new・set_content）
- https://docs.rs/libadwaita/latest/libadwaita/struct.ToolbarView.html （v1_4。add_top_bar・add_bottom_bar・set_content）
- https://docs.rs/libadwaita/latest/libadwaita/struct.HeaderBar.html （pack_start・pack_end・set_title_widget）
- https://docs.rs/libadwaita/latest/libadwaita/struct.WindowTitle.html （new(title, subtitle)・set_subtitle）
- https://docs.rs/libadwaita/latest/libadwaita/struct.StatusPage.html
- https://docs.rs/gtk4/latest/gtk4/index.html （gdk・gio・glib・gsk・graphene の再公開、ToggleButton・MenuButton がある）
- https://docs.rs/gtk4/latest/gtk4/subclass/widget/trait.WidgetImpl.html （snapshot・measure）
- https://docs.rs/gtk4/latest/gtk4/prelude/trait.SnapshotExt.html （append_scaled_texture は v4_10、push_clip・translate・scale）
- https://docs.rs/gsk4/latest/gsk4/enum.ScalingFilter.html （Linear・Nearest・Trilinear）
- https://docs.rs/gtk4/latest/gtk4/struct.Picture.html （倍率・位置を指定する手段が無い）
- https://docs.rs/gtk4/latest/gtk4/prelude/trait.GridExt.html （attach・remove・homogeneous）
- https://docs.rs/gtk4/latest/gtk4/struct.ListView.html （Orientable を実装、scroll_to は v4_12）
- https://docs.rs/gtk4/latest/gtk4/struct.StringList.html ・ https://docs.rs/gtk4/latest/gtk4/struct.SignalListItemFactory.html （v4_8 以降は setup・bind の引数が &Object なので ListItem に downcast する）
- https://docs.rs/gtk4/latest/gtk4/struct.DropDown.html （from_strings・selected・connect_selected_notify）
- https://docs.rs/gtk4/latest/gtk4/struct.MenuButton.html
- https://docs.rs/gtk4/latest/gtk4/prelude/trait.GestureDragExt.html ・ https://docs.rs/gtk4/latest/gtk4/struct.GestureZoom.html
- https://docs.rs/gtk4/latest/gtk4/struct.EventControllerScroll.html （connect_scroll は Propagation を返す）
- https://docs.rs/gtk4/latest/gtk4/struct.ShortcutController.html
- https://docs.rs/gtk4/latest/gtk4/prelude/trait.WidgetExt.html （queue_draw・add_controller・scale_factor）
- https://docs.rs/gtk4/latest/gtk4/struct.DropTarget.html ・ https://docs.rs/gdk4/latest/gdk4/struct.FileList.html （FileList は v4_6、files()）
- https://docs.rs/gtk4/latest/gtk4/struct.FileDialog.html （v4_10。select_folder・open_multiple と _future）
- https://docs.rs/gdk4/latest/gdk4/struct.Texture.html （from_filename は v4_6、for_pixbuf は 4.20 で非推奨）・ https://docs.rs/gdk4/latest/gdk4/prelude/trait.TextureExt.html
- https://docs.rs/gio/latest/gio/struct.ApplicationFlags.html （HANDLES_OPEN）・ https://docs.rs/gio/latest/gio/prelude/trait.ApplicationExtManual.html （connect_open）
- https://docs.rs/crate/image/latest
- https://gtk-rs.org/gtk4-rs/stable/latest/book/project_setup.html ・ https://gtk-rs.org/gtk4-rs/stable/latest/book/libadwaita.html ・ https://gtk-rs.org/gtk4-rs/stable/latest/book/installation_linux.html
- https://packages.fedoraproject.org/pkgs/gtk4/gtk4-devel/ ・ https://packages.fedoraproject.org/pkgs/libadwaita/libadwaita-devel/ ・ https://packages.fedoraproject.org/pkgs/rust/rust/

### 未確認
- gtk::Overlay・gtk::Label・gtk::ScrolledWindow・gtk::ToggleButton のメソッドの形（docs.rs のページを開いていない。どれも GTK 4.0 からある部品）
- ListView を横向きにしたときの見え方・帯の高さの決まり方（作って確かめる）
- `gdk::FileList` を `Value::get` で取り出せるか（FromValue の実装をページで確かめきれなかった）
- `gdk::Texture::from_filename` が読める形式（PNG・JPEG は読める見込み。WebP などは実物で確かめる）
- gdk::Texture を別スレッドで作って渡せるか（読み込みを別スレッドへ移すときに確かめる）
- MVP のビルドに gtk4-devel・libadwaita-devel・gcc 以外が要るか
