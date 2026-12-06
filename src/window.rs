//! 窓の骨組み。上のバーの部品は置くだけで、まだ動かない（単位1）。
//! 引数で渡した画像を並べる（単位3）。1×2・1×3・2×2・3×3 の切りかえは単位6、←→ で送るのは単位7。
//! ズーム・移動の同期と 1:1 の切りかえは sync.rs（単位4・5）。下のサムネイルの帯は thumbnails.rs（単位8）。

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::gallery::Pager;
use crate::image_canvas::ImageCanvas;
use crate::layout::Layout;
use crate::sync::ViewSync;
use crate::thumbnails::Strip;
use crate::view_state::ViewState;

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

/* サムネイルの帯。範囲に入る項目の枠をつなげて、1つの青い角丸の枠に見せる */
.mikurabe-strip {
    background: none;
}
.mikurabe-strip > row {
    padding: 0;
    background: none;
}
.mikurabe-thumb {
    border: 2px solid transparent;
    padding: 6px 4px 2px 4px;
}
.mikurabe-thumb.in-range {
    border-top-color: @accent_bg_color;
    border-bottom-color: @accent_bg_color;
}
.mikurabe-thumb.range-first {
    border-left-color: @accent_bg_color;
    border-top-left-radius: 12px;
    border-bottom-left-radius: 12px;
}
.mikurabe-thumb.range-last {
    border-right-color: @accent_bg_color;
    border-top-right-radius: 12px;
    border-bottom-right-radius: 12px;
}
";

/// `files` が空なら空のときの案内を出す。あれば枚数で決めた並びで、先頭からマスの数まで並べる
pub fn build(app: &adw::Application, files: &[gio::File]) -> adw::ApplicationWindow {
    let initial = Layout::default_for_count(files.len());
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
    grid_choice.set_selected(initial.index());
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

    if files.is_empty() {
        prev.set_sensitive(false);
        next.set_sensitive(false);
        toolbar.set_content(Some(&empty_page()));
    } else {
        // 全マスで共有する表示状態は1つだけ（mvp.md「同期の核」）
        let view = Rc::new(RefCell::new(ViewState::default()));
        let sync = ViewSync::new(view, &zoom, &one_to_one);
        // 1枚以下なら帯は出さない（選ぶものがない）
        let strip = (files.len() >= 2).then(|| Strip::new(files));
        let board = Board::new(files, initial, sync.clone(), title, &prev, &next, strip);
        board.rebuild();
        toolbar.set_content(Some(&board.grid));
        if let Some(strip) = &board.strip {
            toolbar.add_bottom_bar(strip.widget());
            strip.connect_pick({
                let board = Rc::downgrade(&board);
                move |index| {
                    if let Some(board) = board.upgrade() {
                        board.jump_to(index);
                    }
                }
            });
        }
        // 選ぶと並びを組みかえる。ズームと位置（共有の ViewState）はそのまま
        grid_choice.connect_selected_notify({
            let board = Rc::clone(&board);
            move |choice| {
                if let Some(layout) = Layout::from_index(choice.selected()) {
                    board.set_layout(layout);
                }
            }
        });
        prev.connect_clicked({
            let board = Rc::clone(&board);
            move |_| board.go(Pager::prev)
        });
        next.connect_clicked({
            let board = Rc::clone(&board);
            move |_| board.go(Pager::next)
        });
        window.add_controller(page_shortcuts(&board));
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

/// Pager の prev／next
type PageStep = fn(&mut Pager) -> bool;

/// ←→ のキー。矢印キーが先にフォーカス移動に使われないよう、Capture で先に受ける。
/// PageUp／PageDown も同じ（案）
fn page_shortcuts(board: &Rc<Board>) -> gtk::ShortcutController {
    let controller = gtk::ShortcutController::new();
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    let steps: [(&str, PageStep); 2] = [
        ("Left|KP_Left|Page_Up", Pager::prev),
        ("Right|KP_Right|Page_Down", Pager::next),
    ];
    for (keys, step) in steps {
        let board = Rc::clone(board);
        let action = gtk::CallbackAction::new(move |_, _| {
            board.go(step);
            glib::Propagation::Stop
        });
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(keys),
            Some(action),
        ));
    }
    controller
}

/// 渡された画像の全部と、並べる先のグリッド。
/// 画像は初めて表示するときに読み、読んだ Texture は取っておく（並びを切りかえても送っても読み直さない）。
/// どこを表示しているかは `pager`（GTK なし）が持つ
struct Board {
    files: Vec<gio::File>,
    textures: RefCell<Vec<Option<Result<gdk::Texture, String>>>>,
    pager: RefCell<Pager>,
    grid: gtk::Grid,
    sync: Rc<ViewSync>,
    title: adw::WindowTitle,
    /// 下の帯（画像が2枚以上のとき）
    strip: Option<Strip>,
    // ボタンの closure が Board を持つので、こちらからは弱い参照にして輪を作らない
    prev: glib::WeakRef<gtk::Button>,
    next: glib::WeakRef<gtk::Button>,
}

impl Board {
    fn new(
        files: &[gio::File],
        layout: Layout,
        sync: Rc<ViewSync>,
        title: adw::WindowTitle,
        prev: &gtk::Button,
        next: &gtk::Button,
        strip: Option<Strip>,
    ) -> Rc<Self> {
        // マスの大きさはそろえる（homogeneous）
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
        Rc::new(Self {
            files: files.to_vec(),
            textures: RefCell::new(vec![None; files.len()]),
            pager: RefCell::new(Pager::new(files.len(), layout)),
            grid,
            sync,
            title,
            strip,
            prev: prev.downgrade(),
            next: next.downgrade(),
        })
    }

    /// 並びを切りかえる。ページの先頭の画像はそのまま。ズームと位置も変えない
    fn set_layout(&self, layout: Layout) {
        self.pager.borrow_mut().set_layout(layout);
        self.rebuild();
    }

    /// ←→。端では何もしない（ボタンも押せない見た目になっている）
    fn go(&self, step: PageStep) {
        let moved = step(&mut self.pager.borrow_mut());
        if moved {
            self.rebuild();
        }
    }

    /// 帯の絵を押したとき。その画像を含むページへ（Pager の jump_to）
    fn jump_to(&self, index: usize) {
        let moved = self.pager.borrow_mut().jump_to(index);
        if moved {
            self.rebuild();
        }
    }

    /// 今のページでグリッドを組みなおす。古いマスは同期から外して捨てる。
    /// 副題と ←→ の押せる見た目も合わせる
    fn rebuild(&self) {
        // borrow を持ったまま GTK を呼ばない
        let pager = *self.pager.borrow();
        let layout = pager.layout();
        let shown = pager.range();
        self.sync.clear_canvases();
        while let Some(old) = self.grid.first_child() {
            self.grid.remove(&old);
        }
        for cell_index in 0..layout.cells() {
            let image_index = shown.start + cell_index;
            let cell = if shown.contains(&image_index) {
                self.image_cell(image_index)
            } else {
                // 枚数がマスより少ないときは空きマスにして、並びを崩さない
                gtk::Overlay::new()
            };
            cell.set_hexpand(true);
            cell.set_vexpand(true);
            let (row, column) = layout.position(cell_index);
            self.grid.attach(&cell, column as i32, row as i32, 1, 1);
        }
        self.title.set_subtitle(&pager.subtitle());
        if let Some(strip) = &self.strip {
            strip.set_range(shown);
        }
        if let Some(button) = self.prev.upgrade() {
            button.set_sensitive(pager.can_prev());
        }
        if let Some(button) = self.next.upgrade() {
            button.set_sensitive(pager.can_next());
        }
    }

    /// `index` 番目の画像の Texture（なければ読んで取っておく）
    fn texture(&self, index: usize) -> Result<gdk::Texture, String> {
        let mut textures = self.textures.borrow_mut();
        textures[index]
            .get_or_insert_with(|| load_texture(&self.files[index]))
            .clone()
    }

    /// 1マス: 絵（読めなければ理由の文字）＋左下にファイル名
    fn image_cell(&self, index: usize) -> gtk::Overlay {
        let file = &self.files[index];
        let overlay = gtk::Overlay::new();
        match self.texture(index) {
            Ok(texture) => {
                let canvas = ImageCanvas::new(texture, self.sync.view());
                self.sync.attach(&canvas);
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
