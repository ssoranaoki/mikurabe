//! 「★ を starred/ へ移す…」の画面側。確認ダイアログを出し、「移す」なら移して、一覧を開き直す。
//! 何をどこへ移すか・JSON の引っ越し・結果の文は starred.rs（GTK なし）。

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::board::show_toast;
use crate::marks::now_rfc3339;
use crate::starred::{self, DIR_NAME, Plan};
use crate::viewer::Viewer;

const RESPONSE_CANCEL: &str = "cancel";
const RESPONSE_MOVE: &str = "move";

/// メニューを選んだとき。確かめるダイアログを出し、「移す」だけが何かを変える
pub fn ask(viewer: &Rc<Viewer>) {
    let Some(board) = viewer.board() else {
        return;
    };
    let plan = board.starred_plan();
    if plan.moves.is_empty() {
        // 移せるものがない（★ が0枚か、全部に同じ名前がある）。確かめることもないので、知らせるだけ
        let outcome = starred::Outcome {
            conflicts: plan.conflicts,
            ..Default::default()
        };
        for line in starred::summarize(&outcome) {
            show_toast(&viewer.toasts, &line);
        }
        return;
    }

    let dialog = adw::AlertDialog::new(
        Some(&format!(
            "★ の {} 枚を {DIR_NAME}/ へ移しますか？",
            plan.moves.len()
        )),
        Some(&body(&plan)),
    );
    dialog.add_response(RESPONSE_CANCEL, "キャンセル");
    dialog.add_response(RESPONSE_MOVE, "移す");
    dialog.set_response_appearance(RESPONSE_MOVE, adw::ResponseAppearance::Suggested);
    // Enter で誤って移さないよう、既定も閉じたときもキャンセル
    dialog.set_default_response(Some(RESPONSE_CANCEL));
    dialog.set_close_response(RESPONSE_CANCEL);

    let window = viewer.window.upgrade();
    let viewer = Rc::downgrade(viewer);
    glib::spawn_future_local(async move {
        let response = dialog.choose_future(window.as_ref()).await;
        // （if let の && つなぎは Rust 1.88 から。rust-version 1.85 に合わせて分ける）
        if response != RESPONSE_MOVE {
            return;
        }
        if let Some(viewer) = viewer.upgrade() {
            run(&viewer, &plan);
        }
    });
}

/// ダイアログの本文: 移す先（複数あれば全部）・同じ名前で移さない数・取り消せないこと
fn body(plan: &Plan) -> String {
    let dirs: Vec<String> = plan
        .destinations()
        .iter()
        .map(|dir| dir.display().to_string())
        .collect();
    let mut text = format!("移す先:\n{}", dirs.join("\n"));
    if !plan.conflicts.is_empty() {
        text.push_str(&format!(
            "\n\n同じ名前がある {} 枚は移しません。",
            plan.conflicts.len()
        ));
    }
    text.push_str("\n\n元に戻す機能はありません。");
    text
}

/// 移して、移した画像を除いた一覧で開き直し、結果を Toast で知らせる
fn run(viewer: &Rc<Viewer>, plan: &Plan) {
    let Some(board) = viewer.board() else {
        return;
    };
    let before = board.image_paths();
    let outcome = starred::execute(plan, &now_rfc3339());
    if !outcome.moved.is_empty() {
        // 並びと、残った印の見た目は、開き直して JSON から戻す（移した画像は一覧から外れる）
        let rest: Vec<_> = before
            .into_iter()
            .filter(|path| !outcome.moved.contains(path))
            .collect();
        viewer.open(&rest);
    }
    for line in starred::summarize(&outcome) {
        show_toast(&viewer.toasts, &line);
    }
}
