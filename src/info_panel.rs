//! 右の情報欄（v0.2 単位2）。adw::OverlaySplitView の右側に、対象のマスの画像の情報を縦に並べる。
//!
//! - 欄の開け閉め・中身の差しかえだけをする。どのマスを対象にするか・メタデータを読むのは Board（window.rs）
//! - 値が無い項目は「—」（空欄にしない）。ネガティブとモデル名は、あるときだけ行ごと出す
//! - プロンプトなどは折り返し、選んでコピーできる。シード・プロンプト・ネガティブには「コピー」ボタンも付く
//!   （複数見つかったときにコピーするのは代表＝先頭の1件）
//! - 文字の組み立ては info_text.rs（GTK なし）

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;

use crate::comfy::ComfyMeta;
use crate::info_text::{self, MISSING};
use crate::marks::Mark;

/// 欄の幅（論理ピクセル）の範囲
const MIN_WIDTH: f64 = 280.0;
const MAX_WIDTH: f64 = 400.0;

const LOADING: &str = "読み込み中…";

/// すぐ分かる項目（ファイル名と、読み込み済みの絵の寸法）
pub struct Head {
    pub name: String,
    pub dimensions: Option<(i32, i32)>,
    /// 印（★・×）。付いていなければ「—」
    pub mark: Option<Mark>,
}

/// 別スレッドで読む項目
#[derive(Clone, Default)]
pub struct Body {
    pub size: Option<u64>,
    pub comfy: ComfyMeta,
}

/// 見出し＋値の1行
struct Row {
    root: gtk::Box,
    value: gtk::Label,
    copy: Option<(gtk::Button, Rc<RefCell<Option<String>>>)>,
}

impl Row {
    fn new(title: &str, with_copy: bool, separator: bool, selectable: bool) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 4);
        if separator {
            root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        }
        let heading = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let title = gtk::Label::builder()
            .label(title)
            .xalign(0.0)
            .hexpand(true)
            .css_classes(["caption-heading", "dim-label"])
            .build();
        heading.append(&title);

        let copy = with_copy.then(|| {
            let text = Rc::new(RefCell::new(None::<String>));
            let button = gtk::Button::from_icon_name("edit-copy-symbolic");
            button.add_css_class("flat");
            button.add_css_class("circular");
            button.set_tooltip_text(Some("コピー"));
            button.set_visible(false);
            button.connect_clicked({
                let text = Rc::clone(&text);
                move |button| {
                    let Some(text) = text.borrow().clone() else {
                        return;
                    };
                    button.clipboard().set_text(&text);
                    // コピーできたことを、アイコンを一瞬かえて知らせる
                    button.set_icon_name("object-select-symbolic");
                    let button = button.downgrade();
                    glib::timeout_add_local_once(Duration::from_millis(1200), move || {
                        if let Some(button) = button.upgrade() {
                            button.set_icon_name("edit-copy-symbolic");
                        }
                    });
                }
            });
            heading.append(&button);
            (button, text)
        });
        root.append(&heading);

        let value = gtk::Label::builder()
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .selectable(selectable)
            .build();
        root.append(&value);
        Self { root, value, copy }
    }

    /// 値を入れる。None は「—」。`copy` はコピーボタンが押されたときの文字
    fn set(&self, text: Option<&str>, copy: Option<&str>) {
        self.root.set_visible(true);
        match text {
            Some(text) => {
                self.value.set_text(text);
                self.value.remove_css_class("dim-label");
            }
            None => {
                self.value.set_text(MISSING);
                self.value.add_css_class("dim-label");
            }
        }
        if let Some((button, slot)) = &self.copy {
            *slot.borrow_mut() = copy.map(str::to_owned);
            button.set_visible(copy.is_some());
        }
    }

    fn set_loading(&self) {
        self.value.set_text(LOADING);
        self.value.add_css_class("dim-label");
        if let Some((button, slot)) = &self.copy {
            *slot.borrow_mut() = None;
            button.set_visible(false);
        }
    }

    /// あるときだけ出す行。None なら行ごと隠す
    fn set_optional(&self, text: Option<&str>, copy: Option<&str>) {
        if text.is_some() {
            self.set(text, copy);
        } else {
            self.root.set_visible(false);
        }
    }
}

pub struct InfoPanel {
    split: adw::OverlaySplitView,
    name: Row,
    mark: Row,
    dimensions: Row,
    size: Row,
    seed: Row,
    prompt: Row,
    negative: Row,
    model: Row,
}

impl InfoPanel {
    pub fn new() -> Rc<Self> {
        let name = Row::new("ファイル名", false, false, true);
        name.value.set_wrap(false);
        name.value.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        let panel = Self {
            split: adw::OverlaySplitView::new(),
            name,
            mark: Row::new("印", false, true, false),
            dimensions: Row::new("寸法", false, true, true),
            size: Row::new("ファイルサイズ", false, true, true),
            seed: Row::new("シード", true, true, true),
            prompt: Row::new("プロンプト", true, true, true),
            negative: Row::new("ネガティブ", true, true, true),
            model: Row::new("モデル", false, true, true),
        };

        let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
        column.set_margin_top(12);
        column.set_margin_bottom(12);
        column.set_margin_start(16);
        column.set_margin_end(16);
        for row in panel.rows() {
            column.append(&row.root);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&column)
            .build();

        panel.split.set_sidebar(Some(&scroll));
        panel.split.set_sidebar_position(gtk::PackType::End);
        panel.split.set_show_sidebar(false);
        panel.split.set_min_sidebar_width(MIN_WIDTH);
        panel.split.set_max_sidebar_width(MAX_WIDTH);
        panel.clear();
        Rc::new(panel)
    }

    fn rows(&self) -> [&Row; 8] {
        [
            &self.name,
            &self.mark,
            &self.dimensions,
            &self.size,
            &self.seed,
            &self.prompt,
            &self.negative,
            &self.model,
        ]
    }

    /// 欄と中身（グリッド）をまとめた部品。ToolbarView の content に置く
    pub fn split_view(&self) -> &adw::OverlaySplitView {
        &self.split
    }

    /// 欄の左側（グリッドや案内）を差しかえる
    pub fn set_content(&self, content: Option<&impl IsA<gtk::Widget>>) {
        self.split.set_content(content);
    }

    pub fn is_open(&self) -> bool {
        self.split.shows_sidebar()
    }

    pub fn toggle(&self) {
        self.split.set_show_sidebar(!self.split.shows_sidebar());
    }

    /// 開け閉めされたとき（ボタン・キー・狭い窓で外を押して閉じたとき、どれでも）
    pub fn connect_open_changed(&self, f: impl Fn(bool) + 'static) {
        self.split
            .connect_show_sidebar_notify(move |split| f(split.shows_sidebar()));
    }

    /// 対象の画像がないとき（画像なし）。全部「—」
    pub fn clear(&self) {
        self.show(
            &Head {
                name: String::new(),
                dimensions: None,
                mark: None,
            },
            Some(&Body::default()),
        );
        self.name.set(None, None);
    }

    /// 対象の画像の情報を出す。`body` が None のときは読み込み中（前の画像の値は残さない）
    pub fn show(&self, head: &Head, body: Option<&Body>) {
        self.name.set(
            Some(&head.name)
                .filter(|n| !n.is_empty())
                .map(String::as_str),
            None,
        );
        self.name.value.set_tooltip_text(Some(&head.name));
        self.mark.set(info_text::mark_text(head.mark), None);
        let dimensions = head
            .dimensions
            .map(|(w, h)| info_text::format_dimensions(w, h));
        self.dimensions.set(dimensions.as_deref(), None);

        let Some(body) = body else {
            for row in [&self.size, &self.seed, &self.prompt] {
                row.root.set_visible(true);
                row.set_loading();
            }
            self.negative.root.set_visible(false);
            self.model.root.set_visible(false);
            return;
        };
        let comfy = &body.comfy;
        let size = body.size.map(info_text::format_size);
        self.size.set(size.as_deref(), None);

        let seeds = info_text::seeds_text(&comfy.seeds);
        let seed_copy = comfy.seed().map(|s| s.to_string());
        self.seed.set(seeds.as_deref(), seed_copy.as_deref());

        let prompts = info_text::with_others(&comfy.prompts);
        self.prompt.set(prompts.as_deref(), comfy.prompt());

        let negatives = info_text::with_others(&comfy.negatives);
        self.negative
            .set_optional(negatives.as_deref(), comfy.negative());

        let models = info_text::with_others(&comfy.models);
        self.model.set_optional(models.as_deref(), None);
    }
}
