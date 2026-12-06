//! 窓の中身を入れかえる持ち主（Viewer）。開く（引数・D&D・Ctrl+O）と、画像がないときの案内。
//! 画像を並べる Board は board.rs、キー操作は shortcuts.rs。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::board::{Board, set_drop_down};
use crate::info_panel::InfoPanel;
use crate::layout::Layout;
use crate::source;
use crate::sync::ViewSync;
use crate::thumbnails::Strip;
use crate::view_state::ViewState;

/// 窓の中身を入れかえる持ち主。上のバーの部品と、いまの Board（なければ案内）を持つ
pub struct Viewer {
    pub window: glib::WeakRef<adw::ApplicationWindow>,
    pub toolbar: adw::ToolbarView,
    pub title: adw::WindowTitle,
    pub prev: gtk::Button,
    pub next: gtk::Button,
    pub grid_choice: gtk::DropDown,
    pub sync: Rc<ViewSync>,
    /// 右の情報欄（窓の間ずっと同じもの。中身のグリッドだけ入れかえる）
    pub panel: Rc<InfoPanel>,
    /// 保存できないときなどの知らせ（窓の中身の上に出る）
    pub toasts: adw::ToastOverlay,
    /// 主メニューの「★ を starred/ へ移す…」（★ が無いときは押せない）
    pub move_starred: gio::SimpleAction,
    pub board: RefCell<Option<Rc<Board>>>,
}

impl Viewer {
    pub fn board(&self) -> Option<Rc<Board>> {
        self.board.borrow().clone()
    }

    /// 「★ を移す」を押せるのは、★ が1枚以上あるときだけ
    pub fn update_move_starred(&self) {
        let any = self.board().is_some_and(|board| board.star_count() > 0);
        self.move_starred.set_enabled(any);
    }

    /// `inputs`（ファイルとフォルダ）を開く。いまの一覧は置きかえる（足さない）。
    /// 表示状態は Fit に戻し、古い Board・帯・マスは捨てる。画像が1枚もなければ理由を出す
    pub fn open(self: &Rc<Self>, inputs: &[PathBuf]) {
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
            self.panel.clone(),
            self.toasts.clone(),
        );
        board.grid_choice.set(Some(&self.grid_choice));
        self.panel.set_content(Some(&board.grid));
        board.rebuild();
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
        board.connect_marks_changed({
            let viewer = Rc::downgrade(self);
            move || {
                if let Some(viewer) = viewer.upgrade() {
                    viewer.update_move_starred();
                }
            }
        });
        self.board.replace(Some(board));
        self.update_move_starred();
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
        self.panel.set_content(Some(&page));
        self.panel.clear();
        self.update_move_starred();
    }

    /// ファイル選択の窓を出す。`folders` ならフォルダ（複数）、そうでなければ画像ファイル（複数）。
    /// GTK のファイル選択は、ファイルとフォルダを1つの窓では選べない
    pub fn choose(self: &Rc<Self>, folders: bool) {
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

/// 窓へのドロップ（ファイル・フォルダ、複数可）
pub fn drop_target(viewer: &Rc<Viewer>) -> gtk::DropTarget {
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
