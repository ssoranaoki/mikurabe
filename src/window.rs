//! 窓の骨組み。上のバーの部品は置くだけで、まだ動かない（単位1）。
//! 引数で渡した画像を 2×2 で並べる（単位3）。
//! ズーム・移動の同期と 1:1 の切りかえは sync.rs（単位4・5）。

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio};

use crate::image_canvas::ImageCanvas;
use crate::sync::ViewSync;
use crate::view_state::ViewState;

/// グリッド枚数の選択肢。並びは DropDown の位置と同じ。
const GRID_CHOICES: [&str; 3] = ["1×2", "2×2", "3×3"];
/// 最初に選んでおくグリッド。切りかえ（単位6）までは 2×2 だけなので、表示もそれに合わせる
const DEFAULT_GRID: u32 = 1;
/// 2×2 の行と列
const GRID_ROWS: usize = 2;
const GRID_COLUMNS: usize = 2;
/// マスの間のすき間（論理ピクセル）
const GRID_SPACING: i32 = 4;

/// ファイル名ラベルの見た目。見本の「暗い半透明の小さな札」
const CSS: &str = "
.mikurabe-filename {
    background-color: rgba(0, 0, 0, 0.6);
    color: white;
    padding: 2px 8px;
    border-radius: 4px;
    margin: 6px;
}
";

/// `files` が空なら空のときの案内を出す。あれば先頭から 2×2 のマスの数まで並べる
pub fn build(app: &adw::Application, files: &[gio::File]) -> adw::ApplicationWindow {
    let shown = &files[..files.len().min(GRID_ROWS * GRID_COLUMNS)];
    let subtitle = if shown.is_empty() {
        "画像なし".to_owned()
    } else {
        format!("{} 枚", shown.len())
    };
    let title = adw::WindowTitle::new("mikurabe", &subtitle);

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&title));

    let prev = gtk::Button::from_icon_name("go-previous-symbolic");
    prev.set_tooltip_text(Some("前の画像"));
    let next = gtk::Button::from_icon_name("go-next-symbolic");
    next.set_tooltip_text(Some("次の画像"));
    header.pack_start(&prev);
    header.pack_start(&next);

    let grid_choice = gtk::DropDown::from_strings(&GRID_CHOICES);
    grid_choice.set_selected(DEFAULT_GRID);
    grid_choice.set_tooltip_text(Some("並べる枚数"));

    let one_to_one = gtk::ToggleButton::with_label("1:1");
    one_to_one.set_tooltip_text(Some("等倍で表示（1）"));

    // ラベルは ViewSync が今の倍率で書きかえる
    let zoom = gtk::MenuButton::new();
    zoom.set_tooltip_text(Some("倍率"));
    zoom.set_menu_model(Some(&zoom_menu()));

    // pack_end は右端から順に置くので、見本の左→右（枚数・1:1・倍率）の逆に入れる
    header.pack_end(&zoom);
    header.pack_end(&one_to_one);
    header.pack_end(&grid_choice);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("mikurabe")
        .default_width(1280)
        .default_height(860)
        .content(&toolbar)
        .build();

    if shown.is_empty() {
        toolbar.set_content(Some(&empty_page()));
    } else {
        // 全マスで共有する表示状態は1つだけ（mvp.md「同期の核」）
        let view = Rc::new(RefCell::new(ViewState::default()));
        let sync = ViewSync::new(view, &zoom, &one_to_one);
        toolbar.set_content(Some(&image_grid(shown, &sync)));
        window.add_controller(sync.shortcuts());
        sync.watch_scale(&window);
    }
    window
}

fn empty_page() -> adw::StatusPage {
    let empty = adw::StatusPage::new();
    empty.set_icon_name(Some("image-x-generic-symbolic"));
    empty.set_title("画像を開いてください");
    empty.set_description(Some(
        "ファイルを引数で渡すか、窓にドロップします（ドロップはまだ使えません）",
    ));
    empty
}

/// アプリ全体に1回だけ入れる（main の startup から呼ぶ）
pub fn load_css() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// 2×2 のグリッド。マスの大きさはそろえる（homogeneous）
fn image_grid(files: &[gio::File], sync: &Rc<ViewSync>) -> gtk::Grid {
    let grid = gtk::Grid::builder()
        .row_homogeneous(true)
        .column_homogeneous(true)
        .row_spacing(GRID_SPACING)
        .column_spacing(GRID_SPACING)
        .margin_start(GRID_SPACING)
        .margin_end(GRID_SPACING)
        .margin_top(GRID_SPACING)
        .margin_bottom(GRID_SPACING)
        .build();
    for index in 0..GRID_ROWS * GRID_COLUMNS {
        let cell = match files.get(index) {
            Some(file) => image_cell(file, sync),
            // 枚数がマスより少ないときは空きマスにして、2×2 の並びを崩さない
            None => gtk::Overlay::new(),
        };
        cell.set_hexpand(true);
        cell.set_vexpand(true);
        grid.attach(
            &cell,
            (index % GRID_COLUMNS) as i32,
            (index / GRID_COLUMNS) as i32,
            1,
            1,
        );
    }
    grid
}

/// 1マス: 絵（読めなければ理由の文字）＋左下にファイル名
fn image_cell(file: &gio::File, sync: &Rc<ViewSync>) -> gtk::Overlay {
    let overlay = gtk::Overlay::new();
    match load_texture(file) {
        Ok(texture) => {
            let canvas = ImageCanvas::new(texture, sync.view());
            sync.attach(&canvas);
            overlay.set_child(Some(&canvas));
        }
        Err(message) => {
            let label = gtk::Label::new(Some(&format!("読めません\n{message}")));
            label.set_wrap(true);
            label.set_justify(gtk::Justification::Center);
            label.add_css_class("error");
            overlay.set_child(Some(&label));
        }
    }

    let name = file
        .basename()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| file.uri().to_string());
    let label = gtk::Label::new(Some(&name));
    label.set_halign(gtk::Align::Start);
    label.set_valign(gtk::Align::End);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label.add_css_class("mikurabe-filename");
    overlay.add_overlay(&label);
    overlay
}

/// 同期で読む（重ければ別スレッドへ移す単位を足す。mvp.md）
fn load_texture(file: &gio::File) -> Result<gdk::Texture, String> {
    let path = file
        .path()
        .ok_or_else(|| "ローカルのファイルではありません".to_owned())?;
    gdk::Texture::from_filename(path).map_err(|e| e.message().to_owned())
}

/// 倍率の一覧。項目の action（win.zoom-to）はまだ登録していないので、押せない表示になる。
fn zoom_menu() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Fit"), Some("win.zoom-to::fit"));
    for percent in ["25", "50", "100", "200", "400", "800"] {
        menu.append(
            Some(&format!("{percent}%")),
            Some(&format!("win.zoom-to::{percent}")),
        );
    }
    menu
}
