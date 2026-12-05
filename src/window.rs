//! 窓の骨組み（単位1: 空のウィンドウ）。上のバーの部品は置くだけで、まだ動かない。

use adw::prelude::*;
use gtk::gio;

/// グリッド枚数の選択肢。並びは DropDown の位置と同じ。
const GRID_CHOICES: [&str; 3] = ["1×2", "2×2", "3×3"];
/// 最初に選んでおくグリッド（見本に合わせて 3×3）。
const DEFAULT_GRID: u32 = 2;

pub fn build(app: &adw::Application) -> adw::ApplicationWindow {
    let title = adw::WindowTitle::new("mikurabe", "画像なし");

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
    one_to_one.set_tooltip_text(Some("等倍で表示"));

    let zoom = gtk::MenuButton::new();
    zoom.set_label("100%");
    zoom.set_tooltip_text(Some("倍率"));
    zoom.set_menu_model(Some(&zoom_menu()));

    // pack_end は右端から順に置くので、見本の左→右（枚数・1:1・倍率）の逆に入れる
    header.pack_end(&zoom);
    header.pack_end(&one_to_one);
    header.pack_end(&grid_choice);

    let empty = adw::StatusPage::new();
    empty.set_icon_name(Some("image-x-generic-symbolic"));
    empty.set_title("画像を開いてください");
    empty.set_description(Some(
        "ファイルを引数で渡すか、窓にドロップします（まだ使えません）",
    ));

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&empty));

    adw::ApplicationWindow::builder()
        .application(app)
        .title("mikurabe")
        .default_width(1280)
        .default_height(860)
        .content(&toolbar)
        .build()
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
