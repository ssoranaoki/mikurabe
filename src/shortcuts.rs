//! キーボードの操作（ショートカット）。窓に1度だけ付ける（`install`）。
//! ←→・PageUp/Down（ページ送り）、Ctrl+O（開く）、Enter/Esc（1枚表示）、i（情報欄）、s・x（★・×の印）。ズーム・1:1 は sync.rs。

use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::glib;

use crate::board::PageStep;
use crate::gallery::Pager;
use crate::marks::Mark;
use crate::viewer::Viewer;

/// 窓にキーボードの操作をすべて付ける。Viewer は弱い参照で持つ
pub fn install(window: &adw::ApplicationWindow, viewer: &Rc<Viewer>) {
    window.add_controller(page_shortcuts(viewer));
    window.add_controller(open_shortcuts(viewer));
    window.add_controller(single_shortcuts(viewer));
    window.add_controller(info_shortcuts(viewer));
    window.add_controller(mark_shortcuts(viewer));
}

/// ←→（とボタン）。いまの Board があれば送る
pub fn step_page(viewer: &Weak<Viewer>, step: PageStep) {
    if let Some(board) = viewer.upgrade().and_then(|viewer| viewer.board()) {
        board.go(step);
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

/// i（情報欄の開け閉め）。ほかの操作と同じく通常の順で受ける
fn info_shortcuts(viewer: &Rc<Viewer>) -> gtk::ShortcutController {
    let controller = gtk::ShortcutController::new();
    let viewer = Rc::downgrade(viewer);
    let action = gtk::CallbackAction::new(move |_, _| {
        if let Some(viewer) = viewer.upgrade() {
            viewer.panel.toggle();
        }
        glib::Propagation::Stop
    });
    controller.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("i"),
        Some(action),
    ));
    controller
}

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

/// s（★）・x（×）。対象のマスの印を切りかえる。i と同じく通常の順で受ける
fn mark_shortcuts(viewer: &Rc<Viewer>) -> gtk::ShortcutController {
    let controller = gtk::ShortcutController::new();
    for (key, mark) in [("s", Mark::Star), ("x", Mark::Reject)] {
        let viewer = Rc::downgrade(viewer);
        let action = gtk::CallbackAction::new(move |_, _| {
            match viewer.upgrade().and_then(|viewer| viewer.board()) {
                Some(board) => {
                    board.toggle_mark(mark);
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(key),
            Some(action),
        ));
    }
    controller
}
