//! 窓の骨組み。上のバーの部品を並べ、Viewer（viewer.rs）に渡す。
//! 画像を並べる Board は board.rs、キー操作は shortcuts.rs、見た目の CSS は style.rs。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::board::set_drop_down;
use crate::gallery::Pager;
use crate::info_panel::InfoPanel;
use crate::layout::Layout;
use crate::shortcuts;
use crate::starred_ui;
use crate::sync::ViewSync;
use crate::view_state::ViewState;
use crate::viewer::{self, Viewer};

/// 窓を作る。`files` は引数で渡されたもの（ファイルもフォルダも）。空なら案内を出す。
/// 開くたびに、この窓の中身（Board・帯）を入れかえる（`Viewer::open`）
pub fn build(app: &adw::Application, files: &[gio::File]) -> adw::ApplicationWindow {
    let title = adw::WindowTitle::new("mikurabe", "画像なし");

    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&title));

    let prev = gtk::Button::from_icon_name("go-previous-symbolic");
    prev.set_tooltip_text(Some("前の画像"));
    let next = gtk::Button::from_icon_name("go-next-symbolic");
    next.set_tooltip_text(Some("次の画像"));
    header.pack_start(&prev);
    header.pack_start(&next);

    let labels = Layout::ALL.map(Layout::label);
    let grid_choice = gtk::DropDown::from_strings(&labels);
    set_drop_down(&grid_choice, Layout::default_for_count(0));
    grid_choice.set_tooltip_text(Some("並べる枚数"));

    let one_to_one = gtk::ToggleButton::with_label("1:1");
    one_to_one.set_tooltip_text(Some("等倍で表示（1）"));

    // ラベルは ViewSync が今の倍率で書きかえる
    let zoom = gtk::MenuButton::new();
    zoom.set_tooltip_text(Some("倍率"));
    zoom.set_menu_model(Some(&zoom_menu()));

    // 情報欄の開け閉め（i キーと同じ）。欄の show-sidebar と結ぶ
    let info_toggle = gtk::ToggleButton::new();
    info_toggle.set_icon_name("sidebar-show-right-symbolic");
    info_toggle.set_tooltip_text(Some("情報（i）"));
    let panel = InfoPanel::new();
    panel
        .split_view()
        .bind_property("show-sidebar", &info_toggle, "active")
        .bidirectional()
        .sync_create()
        .build();

    // 主メニュー。★ が無いあいだは「★ を starred/ へ移す…」は押せない（Viewer が合わせる）
    let main_menu = gtk::MenuButton::new();
    main_menu.set_icon_name("open-menu-symbolic");
    main_menu.set_tooltip_text(Some("メニュー"));
    main_menu.set_menu_model(Some(&main_menu_model()));
    let move_starred = gio::SimpleAction::new("move-starred", None);
    move_starred.set_enabled(false);

    // pack_end は右端から順に置くので、見本の左→右（枚数・1:1・倍率・情報・メニュー）の逆に入れる
    header.pack_end(&main_menu);
    header.pack_end(&info_toggle);
    header.pack_end(&zoom);
    header.pack_end(&one_to_one);
    header.pack_end(&grid_choice);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    // 中身（グリッドや案内）は、情報欄の OverlaySplitView の content に入れかえる
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(panel.split_view()));
    toolbar.set_content(Some(&toasts));
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("mikurabe")
        .default_width(1280)
        .default_height(860)
        .content(&toolbar)
        .build();

    // 狭い窓では欄をグリッドの横に並べず、上に重ねて出す
    if let Ok(condition) = adw::BreakpointCondition::parse("max-width: 720sp") {
        let breakpoint = adw::Breakpoint::new(condition);
        breakpoint.add_setters(&[(panel.split_view(), "collapsed", true)]);
        window.add_breakpoint(breakpoint);
    }

    // 全マスで共有する表示状態は1つだけ（mvp.md「同期の核」）。窓の間ずっと同じものを使い、開くたびに Fit へ戻す
    let sync = ViewSync::new(
        Rc::new(RefCell::new(ViewState::default())),
        &zoom,
        &one_to_one,
    );
    let viewer = Rc::new(Viewer {
        window: window.downgrade(),
        toolbar,
        title,
        prev,
        next,
        grid_choice,
        sync,
        panel,
        toasts,
        move_starred: move_starred.clone(),
        board: RefCell::new(None),
    });
    window.add_action(&move_starred);
    move_starred.connect_activate({
        let viewer = Rc::downgrade(&viewer);
        move |_, _| {
            if let Some(viewer) = viewer.upgrade() {
                starred_ui::ask(&viewer);
            }
        }
    });
    // 欄が開いたら、いまの対象の情報を出す（閉じている間は読まない）
    viewer.panel.connect_open_changed({
        let viewer = Rc::downgrade(&viewer);
        move |open| {
            if let (true, Some(board)) = (open, viewer.upgrade().and_then(|v| v.board())) {
                board.refresh_info();
            }
        }
    });

    // closure は Viewer を弱い参照で持つ（Viewer が部品を持つので、輪を作らない）
    viewer.grid_choice.connect_selected_notify({
        let viewer = Rc::downgrade(&viewer);
        move |choice| {
            let board = viewer.upgrade().and_then(|viewer| viewer.board());
            if let (Some(board), Some(layout)) = (board, Layout::from_index(choice.selected())) {
                board.set_layout(layout);
            }
        }
    });
    viewer.prev.connect_clicked({
        let viewer = Rc::downgrade(&viewer);
        move |_| shortcuts::step_page(&viewer, Pager::prev)
    });
    viewer.next.connect_clicked({
        let viewer = Rc::downgrade(&viewer);
        move |_| shortcuts::step_page(&viewer, Pager::next)
    });
    shortcuts::install(&window, &viewer);
    window.add_controller(viewer.sync.shortcuts());
    window.add_controller(viewer::drop_target(&viewer));
    viewer.sync.watch_scale(&window);

    // Viewer を窓が閉じるまで生かす。ほかの closure は弱い参照しか持たないので、ここで1つだけ強く持つ。
    // （これが無いと build を抜けた時点で Viewer が消え、D&D・Ctrl+O・←→ が何もしなくなる）
    // 輪にはならない: 窓 → この closure → Viewer → 窓の子の部品（窓そのものは弱い参照）
    window.connect_close_request({
        let viewer = Rc::clone(&viewer);
        move |_| {
            let _keep_alive = &viewer;
            glib::Propagation::Proceed
        }
    });

    let paths: Vec<PathBuf> = files.iter().filter_map(gio::File::path).collect();
    viewer.open(&paths);
    window
}

/// 主メニュー（倍率メニューとは別）
fn main_menu_model() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("★ を starred/ へ移す…"), Some("win.move-starred"));
    menu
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
