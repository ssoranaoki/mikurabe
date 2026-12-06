//! 窓の骨組み。上のバーの部品は置くだけで、まだ動かない（単位1）。
//! 1枚表示（単位10）は Layout::Single のページ（Pager が戻り先を覚える）。ダブルクリック・Enter で入り、ダブルクリック・Esc で戻る。
//! 画像を並べる（単位3）。開く（引数・D&D・Ctrl+O）と窓の中身を入れかえる（単位9、source.rs が一覧を作る）。1×2・1×3・2×2・3×3 の切りかえは単位6、←→ で送るのは単位7。
//! ズーム・移動の同期と 1:1 の切りかえは sync.rs（単位4・5）。下のサムネイルの帯は thumbnails.rs（単位8）。

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::gallery::Pager;
use crate::image_canvas::ImageCanvas;
use crate::layout::Layout;
use crate::source;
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
        board: RefCell::new(None),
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
        move |_| step_page(&viewer, Pager::prev)
    });
    viewer.next.connect_clicked({
        let viewer = Rc::downgrade(&viewer);
        move |_| step_page(&viewer, Pager::next)
    });
    window.add_controller(page_shortcuts(&viewer));
    window.add_controller(open_shortcuts(&viewer));
    window.add_controller(single_shortcuts(&viewer));
    window.add_controller(viewer.sync.shortcuts());
    window.add_controller(drop_target(&viewer));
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

/// 並べ方の DropDown を `layout` の表示にする。DropDown に無い並び（1枚表示）は何も選ばない
fn set_drop_down(choice: &gtk::DropDown, layout: Layout) {
    choice.set_selected(layout.index().unwrap_or(gtk::INVALID_LIST_POSITION));
}

/// ←→（とボタン）。いまの Board があれば送る
fn step_page(viewer: &Weak<Viewer>, step: PageStep) {
    if let Some(board) = viewer.upgrade().and_then(|viewer| viewer.board()) {
        board.go(step);
    }
}

/// 窓の中身を入れかえる持ち主。上のバーの部品と、いまの Board（なければ案内）を持つ
struct Viewer {
    window: glib::WeakRef<adw::ApplicationWindow>,
    toolbar: adw::ToolbarView,
    title: adw::WindowTitle,
    prev: gtk::Button,
    next: gtk::Button,
    grid_choice: gtk::DropDown,
    sync: Rc<ViewSync>,
    board: RefCell<Option<Rc<Board>>>,
}

impl Viewer {
    fn board(&self) -> Option<Rc<Board>> {
        self.board.borrow().clone()
    }

    /// `inputs`（ファイルとフォルダ）を開く。いまの一覧は置きかえる（足さない）。
    /// 表示状態は Fit に戻し、古い Board・帯・マスは捨てる。画像が1枚もなければ理由を出す
    fn open(self: &Rc<Self>, inputs: &[PathBuf]) {
        // 古いものを先に外す（並びを選びなおしても、古い Board に通知が行かないように）
        // （if let の && つなぎは Rust 1.88 から。rust-version 1.85 に合わせて and_then で書く）
        let old_strip = self
            .board
            .take()
            .and_then(|old| old.strip.as_ref().map(|s| s.widget().clone()));
        if let Some(strip) = old_strip {
            self.toolbar.remove(&strip);
        }
        self.sync.clear_canvases();
        self.sync.update_view(ViewState::reset);

        let images = source::collect_images(inputs);
        if images.is_empty() {
            self.show_empty(inputs.is_empty());
            return;
        }
        let files: Vec<gio::File> = images.iter().map(gio::File::for_path).collect();
        let layout = Layout::default_for_count(files.len());
        set_drop_down(&self.grid_choice, layout);

        // 1枚以下なら帯は出さない（選ぶものがない）
        let strip = (files.len() >= 2).then(|| Strip::new(&files));
        let board = Board::new(
            &files,
            layout,
            self.sync.clone(),
            self.title.clone(),
            &self.prev,
            &self.next,
            strip,
        );
        board.grid_choice.set(Some(&self.grid_choice));
        board.rebuild();
        self.toolbar.set_content(Some(&board.grid));
        if let Some(strip) = &board.strip {
            self.toolbar.add_bottom_bar(strip.widget());
            strip.connect_pick({
                let board = Rc::downgrade(&board);
                move |index| {
                    if let Some(board) = board.upgrade() {
                        board.jump_to(index);
                    }
                }
            });
        }
        self.board.replace(Some(board));
    }

    /// 何も並べないときの見た目。`nothing_given` は、そもそも何も渡されていないとき（起動直後）
    fn show_empty(&self, nothing_given: bool) {
        self.prev.set_sensitive(false);
        self.next.set_sensitive(false);
        self.title.set_subtitle("画像なし");
        let page = if nothing_given {
            empty_page(
                "画像を開いてください",
                "画像やフォルダをここにドロップ、または Ctrl+O（フォルダは Ctrl+Shift+O）",
            )
        } else {
            empty_page(
                "開ける画像がありませんでした",
                "フォルダの中に画像がないようです（サブフォルダの中は見ません）。\n\
                 別の画像やフォルダをドロップするか、Ctrl+O で開きなおせます",
            )
        };
        self.toolbar.set_content(Some(&page));
    }

    /// ファイル選択の窓を出す。`folders` ならフォルダ（複数）、そうでなければ画像ファイル（複数）。
    /// GTK のファイル選択は、ファイルとフォルダを1つの窓では選べない
    fn choose(self: &Rc<Self>, folders: bool) {
        let dialog = gtk::FileDialog::new();
        if folders {
            dialog.set_title("フォルダを開く");
        } else {
            dialog.set_title("画像を開く");
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("画像"));
            for extension in source::IMAGE_EXTENSIONS {
                filter.add_suffix(extension);
            }
            let filters = gio::ListStore::new::<gtk::FileFilter>();
            filters.append(&filter);
            dialog.set_filters(Some(&filters));
            dialog.set_default_filter(Some(&filter));
        }
        let window = self.window.upgrade();
        let viewer = Rc::downgrade(self);
        let done = move |result: Result<gio::ListModel, glib::Error>| {
            // 取り消し（閉じた・Esc）はエラーで返るので、何もしない
            let (Ok(list), Some(viewer)) = (result, viewer.upgrade()) else {
                return;
            };
            let paths: Vec<PathBuf> = list
                .iter::<gio::File>()
                .filter_map(Result::ok)
                .filter_map(|file| file.path())
                .collect();
            if !paths.is_empty() {
                viewer.open(&paths);
            }
        };
        if folders {
            dialog.select_multiple_folders(window.as_ref(), gio::Cancellable::NONE, done);
        } else {
            dialog.open_multiple(window.as_ref(), gio::Cancellable::NONE, done);
        }
    }
}

/// Ctrl+O（画像ファイル）・Ctrl+Shift+O（フォルダ）
fn open_shortcuts(viewer: &Rc<Viewer>) -> gtk::ShortcutController {
    let controller = gtk::ShortcutController::new();
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    for (keys, folders) in [("<Control>o", false), ("<Control><Shift>o", true)] {
        let viewer = Rc::downgrade(viewer);
        let action = gtk::CallbackAction::new(move |_, _| {
            if let Some(viewer) = viewer.upgrade() {
                viewer.choose(folders);
            }
            glib::Propagation::Stop
        });
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(keys),
            Some(action),
        ));
    }
    controller
}

/// 窓へのドロップ（ファイル・フォルダ、複数可）
fn drop_target(viewer: &Rc<Viewer>) -> gtk::DropTarget {
    let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    let viewer = Rc::downgrade(viewer);
    target.connect_drop(move |_, value, _, _| {
        let Ok(list) = value.get::<gdk::FileList>() else {
            return false;
        };
        let paths: Vec<PathBuf> = list.files().iter().filter_map(gio::File::path).collect();
        if paths.is_empty() {
            return false;
        }
        // 画像を読むのは、ドロップの処理が終わってから
        let viewer = viewer.clone();
        glib::idle_add_local_once(move || {
            if let Some(viewer) = viewer.upgrade() {
                viewer.open(&paths);
            }
        });
        true
    });
    target
}

fn empty_page(title: &str, description: &str) -> adw::StatusPage {
    let empty = adw::StatusPage::new();
    empty.set_icon_name(Some("image-x-generic-symbolic"));
    empty.set_title(title);
    empty.set_description(Some(description));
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

/// Enter（マウスの乗っているマス、なければ先頭のマスを1枚表示に。1枚表示中は元に戻す）・Esc（1枚表示から戻る）。
/// ポップオーバーや押しているボタンが先に使えるよう、Capture ではなく通常の順で受ける
fn single_shortcuts(viewer: &Rc<Viewer>) -> gtk::ShortcutController {
    let controller = gtk::ShortcutController::new();
    let enter = {
        let viewer = Rc::downgrade(viewer);
        gtk::CallbackAction::new(move |_, _| {
            match viewer.upgrade().and_then(|viewer| viewer.board()) {
                Some(board) => {
                    board.toggle_single(None);
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        })
    };
    controller.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Return|KP_Enter|ISO_Enter"),
        Some(enter),
    ));
    let escape = {
        let viewer = Rc::downgrade(viewer);
        gtk::CallbackAction::new(move |_, _| {
            let left = viewer
                .upgrade()
                .and_then(|viewer| viewer.board())
                .is_some_and(|board| board.leave_single());
            if left {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        })
    };
    controller.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Escape"),
        Some(escape),
    ));
    controller
}

/// Pager の prev／next
type PageStep = fn(&mut Pager) -> bool;

/// ←→ のキー。矢印キーが先にフォーカス移動に使われないよう、Capture で先に受ける。
/// PageUp／PageDown も同じ（案）
fn page_shortcuts(viewer: &Rc<Viewer>) -> gtk::ShortcutController {
    let controller = gtk::ShortcutController::new();
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    let steps: [(&str, PageStep); 2] = [
        ("Left|KP_Left|Page_Up", Pager::prev),
        ("Right|KP_Right|Page_Down", Pager::next),
    ];
    for (keys, step) in steps {
        let viewer = Rc::downgrade(viewer);
        let action = gtk::CallbackAction::new(move |_, _| {
            step_page(&viewer, step);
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
    /// 自分への弱い参照（マスの操作の closure に渡す）
    me: Weak<Board>,
    /// マウスが乗っているマスの画像の番号（Enter で1枚にするマスを決める）
    hover: Cell<Option<usize>>,
    /// 並べ方の DropDown。並びが変わったら表示を合わせる（Viewer が持つ。弱い参照）
    grid_choice: glib::WeakRef<gtk::DropDown>,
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
        Rc::new_cyclic(|me| Self {
            files: files.to_vec(),
            textures: RefCell::new(vec![None; files.len()]),
            pager: RefCell::new(Pager::new(files.len(), layout)),
            grid,
            sync,
            title,
            strip,
            me: me.clone(),
            hover: Cell::new(None),
            grid_choice: glib::WeakRef::new(),
            prev: prev.downgrade(),
            next: next.downgrade(),
        })
    }

    /// 並びを切りかえる。ページの先頭の画像はそのまま。ズームと位置も変えない。
    /// 1枚表示中なら、1枚表示を抜けてその並びにする
    fn set_layout(&self, layout: Layout) {
        {
            let mut pager = self.pager.borrow_mut();
            // すでにその並びなら何もしない（rebuild が DropDown を合わせたときの通知も、ここで止まる）
            if !pager.is_single() && pager.layout() == layout {
                return;
            }
            pager.set_layout(layout);
        }
        self.rebuild();
    }

    /// 1枚表示に入る／出る。`index` はどの画像を1枚にするか。None なら
    /// マウスが乗っているマス、なければ先頭のマス。1枚表示中は `index` に関わらず元に戻す。
    /// ズーム・位置（共有の ViewState）には触れない
    fn toggle_single(&self, index: Option<usize>) {
        let changed = {
            let mut pager = self.pager.borrow_mut();
            if pager.is_single() {
                pager.exit_single()
            } else {
                let index = index.or(self.hover.get()).unwrap_or(pager.range().start);
                pager.enter_single(index)
            }
        };
        if changed {
            self.rebuild();
        }
    }

    /// 1枚表示から戻る（Esc）。1枚表示でなければ何もせず false
    fn leave_single(&self) -> bool {
        let left = self.pager.borrow_mut().exit_single();
        if left {
            self.rebuild();
        }
        left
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
        self.hover.set(None);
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
        if let Some(choice) = self.grid_choice.upgrade() {
            set_drop_down(&choice, layout);
        }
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
        self.add_single_gestures(&overlay, index);
        overlay
    }

    /// マスの操作: ダブルクリックで1枚表示に入る／出る、マウスの乗っているマスを覚える。
    /// ダブルクリックは「離したとき」に見る。ドラッグが始まるとクリックは取り消されるので、
    /// 移動の操作とぶつからない。グリッドを組みかえる（このマスを捨てる）のはクリックの処理が終わってから
    fn add_single_gestures(&self, cell: &gtk::Overlay, index: usize) {
        let click = gtk::GestureClick::new();
        click.set_button(gdk::BUTTON_PRIMARY);
        click.connect_released({
            let board = self.me.clone();
            move |_, n_press, _, _| {
                if n_press != 2 {
                    return;
                }
                let board = board.clone();
                glib::idle_add_local_once(move || {
                    if let Some(board) = board.upgrade() {
                        board.toggle_single(Some(index));
                    }
                });
            }
        });
        cell.add_controller(click);

        let motion = gtk::EventControllerMotion::new();
        motion.connect_enter({
            let board = self.me.clone();
            move |_, _, _| {
                if let Some(board) = board.upgrade() {
                    board.hover.set(Some(index));
                }
            }
        });
        motion.connect_leave({
            let board = self.me.clone();
            move |_| {
                if let Some(board) = board.upgrade() {
                    if board.hover.get() == Some(index) {
                        board.hover.set(None);
                    }
                }
            }
        });
        cell.add_controller(motion);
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
