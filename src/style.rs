//! 見た目（CSS）。アプリ全体に1回だけ入れる（main の startup から呼ぶ）。

use gtk::gdk;

/// ファイル名ラベルの見た目。見本の「暗い半透明の小さな札」
const CSS: &str = "
.mikurabe-filename {
    background-color: rgba(0, 0, 0, 0.6);
    color: white;
    padding: 2px 8px;
    border-radius: 4px;
    margin: 6px;
}

/* 情報欄の対象のマスの枠。画像の上に重ね、マウスは通す */
.mikurabe-target {
    border: 2px solid @accent_bg_color;
    border-radius: 6px;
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

/* 印（★・×）。マスと帯で同じ。× は絵を暗くし、バッジは暗くしない */
.mikurabe-mark-dim {
    background-color: rgba(0, 0, 0, 0.6);
}
.mikurabe-mark-badge {
    margin: 6px;
    min-width: 24px;
    min-height: 24px;
    border-radius: 12px;
    font-weight: bold;
}
.mikurabe-badge-star {
    color: #f5c211;
    font-size: 22px;
    text-shadow: 0 1px 3px rgba(0, 0, 0, 0.8);
}
.mikurabe-badge-reject {
    color: white;
    background-color: #c01c28;
    font-size: 14px;
}
.mikurabe-thumb .mikurabe-mark-badge {
    margin: 2px;
    min-width: 18px;
    min-height: 18px;
    border-radius: 9px;
}
.mikurabe-thumb .mikurabe-badge-star {
    font-size: 16px;
}
.mikurabe-thumb .mikurabe-badge-reject {
    font-size: 11px;
}
";

/// アプリ全体に1回だけ入れる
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
