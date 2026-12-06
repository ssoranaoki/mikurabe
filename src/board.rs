//! 画像を並べるグリッド（Board）。画像の読み込み・マスの組み立て・対象のマス・情報欄への橋渡し。

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::comfy::ComfyMeta;
use crate::gallery::Pager;
use crate::image_canvas::ImageCanvas;
use crate::info_panel::{Body, Head, InfoPanel};
use crate::layout::Layout;
use crate::mark_book::MarkBook;
use crate::marks::{ItemInfo, Mark};
use crate::marks_ui::MarkBadge;
use crate::starred;
use crate::sync::ViewSync;
use crate::thumbnails::Strip;

/// マスの間のすき間（論理ピクセル）
const GRID_SPACING: i32 = 4;

/// 並べ方の DropDown を `layout` の表示にする。DropDown に無い並び（1枚表示）は何も選ばない
pub fn set_drop_down(choice: &gtk::DropDown, layout: Layout) {
    choice.set_selected(layout.index().unwrap_or(gtk::INVALID_LIST_POSITION));
}

/// Pager の prev／next
pub type PageStep = fn(&mut Pager) -> bool;

/// 画像1枚分のメタデータの読み込み状態
#[derive(Clone)]
enum InfoState {
    NotLoaded,
    Loading,
    Ready(Body),
}

/// 渡された画像の全部と、並べる先のグリッド。
/// 画像は初めて表示するときに読み、読んだ Texture は取っておく（並びを切りかえても送っても読み直さない）。
/// どこを表示しているかは `pager`（GTK なし）が持つ
pub struct Board {
    files: Vec<gio::File>,
    textures: RefCell<Vec<Option<Result<gdk::Texture, String>>>>,
    pager: RefCell<Pager>,
    pub grid: gtk::Grid,
    sync: Rc<ViewSync>,
    title: adw::WindowTitle,
    /// 下の帯（画像が2枚以上のとき）
    pub strip: Option<Strip>,
    /// 自分への弱い参照（マスの操作の closure に渡す）
    me: Weak<Board>,
    /// マウスが乗っているマスの画像の番号（Enter で1枚にするマスを決める）
    hover: Cell<Option<usize>>,
    /// 情報欄の対象＝最後にマウスを乗せたマスの画像の番号。マウスが出ても残す。
    /// 表示中のページに無いときは先頭のマス（`target_index`）
    target: Cell<Option<usize>>,
    /// 今のマスの枠（画像の番号, 枠の部品）。対象のマスだけ見せる
    frames: RefCell<Vec<(usize, gtk::Box)>>,
    /// 情報欄と、画像ごとのメタデータ（読んだら取っておく）
    panel: Rc<InfoPanel>,
    infos: RefCell<Vec<InfoState>>,
    /// 印（★・×）。保存と復元もここ（mark_book.rs）
    marks: RefCell<MarkBook>,
    /// 今のマスの印の絵（画像の番号, 絵）
    badges: RefCell<Vec<(usize, MarkBadge)>>,
    /// 保存できないときなどの知らせ
    toasts: adw::ToastOverlay,
    /// 印が変わったときの知らせ先（Viewer が「★ を移す」の押せる状態を合わせる）
    on_marks_changed: RefCell<Option<Box<dyn Fn()>>>,
    /// 並べ方の DropDown。並びが変わったら表示を合わせる（Viewer が持つ。弱い参照）
    pub grid_choice: glib::WeakRef<gtk::DropDown>,
    // ボタンの closure が Board を持つので、こちらからは弱い参照にして輪を作らない
    prev: glib::WeakRef<gtk::Button>,
    next: glib::WeakRef<gtk::Button>,
}

impl Board {
    #[allow(clippy::too_many_arguments)] // Viewer が持つ部品を渡すだけ
    pub fn new(
        files: &[gio::File],
        layout: Layout,
        sync: Rc<ViewSync>,
        title: adw::WindowTitle,
        prev: &gtk::Button,
        next: &gtk::Button,
        strip: Option<Strip>,
        panel: Rc<InfoPanel>,
        toasts: adw::ToastOverlay,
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
        // 開いた画像の印を、それぞれの親フォルダの JSON から戻す。読めないフォルダは上書きしない
        let paths = files
            .iter()
            .map(|file| file.path().unwrap_or_default())
            .collect();
        let (marks, load_errors) = MarkBook::new(paths);
        if let Some(strip) = &strip {
            strip.set_marks(marks.marks());
        }
        for error in load_errors {
            show_toast(
                &toasts,
                &format!("印を読めません（上書きしません）: {error}"),
            );
        }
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
            target: Cell::new(None),
            frames: RefCell::new(Vec::new()),
            panel,
            infos: RefCell::new(vec![InfoState::NotLoaded; files.len()]),
            marks: RefCell::new(marks),
            badges: RefCell::new(Vec::new()),
            toasts,
            on_marks_changed: RefCell::new(None),
            grid_choice: glib::WeakRef::new(),
            prev: prev.downgrade(),
            next: next.downgrade(),
        })
    }

    /// 並びを切りかえる。ページの先頭の画像はそのまま。ズームと位置も変えない。
    /// 1枚表示中なら、1枚表示を抜けてその並びにする
    pub fn set_layout(&self, layout: Layout) {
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
    pub fn toggle_single(&self, index: Option<usize>) {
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
    pub fn leave_single(&self) -> bool {
        let left = self.pager.borrow_mut().exit_single();
        if left {
            self.rebuild();
        }
        left
    }

    /// ←→。端では何もしない（ボタンも押せない見た目になっている）
    pub fn go(&self, step: PageStep) {
        let moved = step(&mut self.pager.borrow_mut());
        if moved {
            self.rebuild();
        }
    }

    /// 帯の絵を押したとき。その画像を含むページへ（Pager の jump_to）
    pub fn jump_to(&self, index: usize) {
        let moved = self.pager.borrow_mut().jump_to(index);
        if moved {
            self.rebuild();
        }
    }

    /// 今のページでグリッドを組みなおす。古いマスは同期から外して捨てる。
    /// 副題と ←→ の押せる見た目も合わせる
    pub fn rebuild(&self) {
        // borrow を持ったまま GTK を呼ばない
        let pager = *self.pager.borrow();
        let layout = pager.layout();
        let shown = pager.range();
        self.sync.clear_canvases();
        self.hover.set(None);
        self.frames.borrow_mut().clear();
        self.badges.borrow_mut().clear();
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
        self.sync_target();
    }

    /// 情報欄の対象の画像の番号。最後に乗せたマスが表示中にあればそれ、なければ先頭のマス
    fn target_index(&self) -> usize {
        let shown = self.pager.borrow().range();
        self.target
            .get()
            .filter(|index| shown.contains(index))
            .unwrap_or(shown.start)
    }

    /// 対象のマスの枠を合わせ、情報欄を更新する
    fn sync_target(&self) {
        let target = self.target_index();
        for (index, frame) in self.frames.borrow().iter() {
            frame.set_visible(*index == target);
        }
        self.refresh_info();
    }

    /// 対象の画像の情報を欄に出す。欄が閉じているときは何もしない（読まない）。
    /// 初めての画像は「読み込み中…」を出し、別スレッドで読む。読んだものは取っておく
    pub fn refresh_info(&self) {
        if !self.panel.is_open() {
            return;
        }
        let index = self.target_index();
        let file = &self.files[index];
        let head = Head {
            name: file
                .basename()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| file.uri().to_string()),
            dimensions: self
                .texture(index)
                .ok()
                .map(|texture| (texture.width(), texture.height())),
            mark: self.marks.borrow().mark(index),
        };
        let state = self.infos.borrow()[index].clone();
        match state {
            InfoState::Ready(body) => self.panel.show(&head, Some(&body)),
            InfoState::Loading => self.panel.show(&head, None),
            InfoState::NotLoaded => {
                self.panel.show(&head, None);
                self.load_info(index);
            }
        }
    }

    /// 窓のスレッドを止めないよう、ファイルサイズとメタデータは別スレッドで読む
    fn load_info(&self, index: usize) {
        let Some(path) = self.files[index].path() else {
            self.infos.borrow_mut()[index] = InfoState::Ready(Body::default());
            self.refresh_info();
            return;
        };
        self.infos.borrow_mut()[index] = InfoState::Loading;
        let board = self.me.clone();
        glib::spawn_future_local(async move {
            let body = gio::spawn_blocking(move || Body {
                size: std::fs::metadata(&path).ok().map(|m| m.len()),
                comfy: ComfyMeta::read(&path),
            })
            .await
            .unwrap_or_default();
            // 読んでいる間に開きなおされていたら Board は無い
            if let Some(board) = board.upgrade() {
                board.infos.borrow_mut()[index] = InfoState::Ready(body);
                // 印を先に付けていたら、読めた情報を JSON に足す
                board.save_info_for_mark(index);
                if board.target_index() == index {
                    board.refresh_info();
                }
            }
        });
    }

    /// s・x。対象のマス（最後にマウスを乗せたマス。1枚表示ならその1枚）の印を切りかえて、その場で保存する。
    /// 同じ印なら外す・別の印なら入れかえる。JSON が読めないフォルダの画像には付けず、Toast で知らせる
    pub fn toggle_mark(&self, mark: Mark) {
        let index = self.target_index();
        let info = self.item_info(index);
        let had_info = info.is_some();
        let result = self.marks.borrow_mut().toggle(index, mark, info);
        match result {
            Err(error) => show_toast(&self.toasts, &format!("印を保存できません: {error}")),
            Ok(toggled) => {
                if let Some(error) = toggled.save_error {
                    show_toast(&self.toasts, &format!("印を保存できません: {error}"));
                }
                self.show_mark(index, toggled.mark);
                // まだ読めていなければ、いま読む（読めたら save_info_for_mark が JSON に足す）
                let not_loaded = matches!(self.infos.borrow()[index], InfoState::NotLoaded);
                if toggled.mark.is_some() && !had_info && not_loaded {
                    self.load_info(index);
                }
            }
        }
    }

    /// マス・帯・情報欄の印の表示を合わせる
    fn show_mark(&self, index: usize, mark: Option<Mark>) {
        for (i, badge) in self.badges.borrow().iter() {
            if *i == index {
                badge.set(mark);
            }
        }
        if let Some(strip) = &self.strip {
            strip.set_mark(index, mark);
        }
        if self.target_index() == index {
            self.refresh_info();
        }
        if let Some(notify) = self.on_marks_changed.borrow().as_ref() {
            notify();
        }
    }

    /// 印が変わったときに呼ぶものを決める（1つだけ）
    pub fn connect_marks_changed(&self, f: impl Fn() + 'static) {
        self.on_marks_changed.replace(Some(Box::new(f)));
    }

    /// ★ の枚数
    pub fn star_count(&self) -> usize {
        starred::star_count(self.marks.borrow().marks())
    }

    /// 開いている画像のパス（並び順）
    pub fn image_paths(&self) -> Vec<PathBuf> {
        self.files.iter().filter_map(gio::File::path).collect()
    }

    /// ★ の画像を starred/ へ移す計画（何も変えない）
    pub fn starred_plan(&self) -> starred::Plan {
        let paths: Vec<PathBuf> = self
            .files
            .iter()
            .map(|file| file.path().unwrap_or_default())
            .collect();
        starred::plan(&paths, self.marks.borrow().marks())
    }

    /// 読めたメタデータ・寸法・ファイルサイズを、JSON に書く形にする。まだ読めていなければ None
    fn item_info(&self, index: usize) -> Option<ItemInfo> {
        let InfoState::Ready(body) = self.infos.borrow()[index].clone() else {
            return None;
        };
        let size = self.texture(index).ok().and_then(|t| {
            Some((
                u32::try_from(t.width()).ok()?,
                u32::try_from(t.height()).ok()?,
            ))
        });
        Some(ItemInfo::from_comfy(&body.comfy, size, body.size))
    }

    /// メタデータを読み終えたとき、その画像に印があれば JSON の記録を更新する
    fn save_info_for_mark(&self, index: usize) {
        if self.marks.borrow().mark(index).is_none() {
            return;
        }
        let Some(info) = self.item_info(index) else {
            return;
        };
        let result = self.marks.borrow_mut().update_info(index, info);
        if let Err(error) = result {
            show_toast(&self.toasts, &format!("印を保存できません: {error}"));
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
        // 印（× は絵とファイル名の札ごと暗くする。バッジは暗くしない）
        let badge = MarkBadge::attach(&overlay);
        badge.set(self.marks.borrow().mark(index));
        self.badges.borrow_mut().push((index, badge));
        // 対象のマスの枠（マウスは通す）
        let frame = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        frame.add_css_class("mikurabe-target");
        frame.set_can_target(false);
        frame.set_visible(false);
        overlay.add_overlay(&frame);
        self.frames.borrow_mut().push((index, frame));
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
                    if board.target.replace(Some(index)) != Some(index) {
                        board.sync_target();
                    }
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

/// 画面の下に短く知らせる。本文は文字としてそのまま出す（エラーの文に & や < があっても崩れない）
pub fn show_toast(toasts: &adw::ToastOverlay, message: &str) {
    let toast = adw::Toast::new(message);
    toast.set_use_markup(false);
    toasts.add_toast(toast);
}
