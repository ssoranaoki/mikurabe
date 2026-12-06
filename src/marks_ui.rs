//! 印（★・×）の絵。マスとサムネイルの帯で同じものを使う。
//!
//! `gtk::Overlay` の上に「暗くする膜」と「右上のバッジ」を重ねる。どちらもマウスは通す。
//! 何を見せるか（記号・色・暗くするか）の決め方は mark_book.rs の `look`（GTK なし）

use adw::prelude::*;

use crate::mark_book::look;
use crate::marks::Mark;

const CLASS_DIM: &str = "mikurabe-mark-dim";
const CLASS_BADGE: &str = "mikurabe-mark-badge";
const CLASS_STAR: &str = "mikurabe-badge-star";
const CLASS_REJECT: &str = "mikurabe-badge-reject";

pub struct MarkBadge {
    dim: gtk::Widget,
    badge: gtk::Label,
}

impl MarkBadge {
    /// `overlay` に膜とバッジを重ねる（いちばん上に足すので、ファイル名の札より後に呼ぶ）。最初は印なし
    pub fn attach(overlay: &gtk::Overlay) -> MarkBadge {
        let dim = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dim.add_css_class(CLASS_DIM);
        dim.set_can_target(false);
        dim.set_visible(false);
        overlay.add_overlay(&dim);

        let badge = gtk::Label::new(None);
        badge.add_css_class(CLASS_BADGE);
        badge.set_halign(gtk::Align::End);
        badge.set_valign(gtk::Align::Start);
        badge.set_can_target(false);
        badge.set_visible(false);
        overlay.add_overlay(&badge);
        MarkBadge {
            dim: dim.upcast(),
            badge,
        }
    }

    /// `attach` で重ねたものを、CSS クラスで探して取り出す（ListView の使い回しの部品から引くため）
    pub fn of(overlay: &gtk::Overlay) -> Option<MarkBadge> {
        let mut dim = None;
        let mut badge = None;
        let mut child = overlay.first_child();
        while let Some(widget) = child {
            if widget.has_css_class(CLASS_DIM) {
                dim = Some(widget.clone());
            } else if widget.has_css_class(CLASS_BADGE) {
                badge = widget.clone().downcast::<gtk::Label>().ok();
            }
            child = widget.next_sibling();
        }
        Some(MarkBadge {
            dim: dim?,
            badge: badge?,
        })
    }

    pub fn set(&self, mark: Option<Mark>) {
        for class in [CLASS_STAR, CLASS_REJECT] {
            self.badge.remove_css_class(class);
        }
        match look(mark) {
            Some(look) => {
                self.badge.set_text(look.glyph);
                self.badge.add_css_class(look.class);
                self.badge.set_visible(true);
                self.dim.set_visible(look.dimmed);
            }
            None => {
                self.badge.set_visible(false);
                self.dim.set_visible(false);
            }
        }
    }
}
