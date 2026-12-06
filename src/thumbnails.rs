//! サムネイルの帯（単位8）。下に小さな絵と番号が横に並び、いま表示中の範囲を青い枠で囲む。
//!
//! - 部品は横向きの gtk::ListView。見えている項目の分だけ部品を作って使い回す
//! - 範囲の枠は、範囲に入る項目の CSS クラス（in-range・range-first・range-last）で、隣どうしをつなげて1つに見せる。
//!   範囲が変わったら、いま見えている項目のクラスを付け直す（`Shared::refresh_frames`）
//! - 小さな絵は、見えた項目から1枚ずつ、アイドルのときに読む（全部を最初に読まない）。
//!   読んだ全体の Texture は帯の大きさに縮めて取っておき、全体はすぐ捨てる（何百枚でもメモリが膨らまない）
//! - 枠・クラスの計算は gallery.rs（GTK なし）
//! - ★／× の印は、項目の絵（ThumbPicture）を gtk::Overlay に入れて右上に重ねる（marks_ui.rs。マスと同じ）

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib, graphene, gsk, prelude::*};

use crate::gallery::{FramePart, frame_part, scroll_offset};
use crate::marks::Mark;
use crate::marks_ui::MarkBadge;

/// サムネイル1枚の大きさ（論理ピクセル）。見本の「90px 前後」
const THUMB_W: i32 = 120;
const THUMB_H: i32 = 90;
/// 帯の高さ（絵＋番号＋枠の余白）。ListView の高さは項目から決まらないので固定にする
const BAR_HEIGHT: i32 = 128;

const CLASS_IN_RANGE: &str = "in-range";
const CLASS_FIRST: &str = "range-first";
const CLASS_LAST: &str = "range-last";

mod imp {
    use super::*;

    /// 縮めた Texture を決まった大きさで描くだけの部品。
    /// gtk::Picture は Texture の物理ピクセルの大きさを望みの大きさにしてしまい、HiDPI で2倍に膨らむので使わない
    #[derive(Default)]
    pub struct ThumbPicture {
        pub texture: RefCell<Option<gdk::Texture>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ThumbPicture {
        const NAME: &'static str = "MikurabeThumbPicture";
        type Type = super::ThumbPicture;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for ThumbPicture {}

    impl WidgetImpl for ThumbPicture {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            if let Some(texture) = self.texture.borrow().as_ref() {
                snapshot.append_scaled_texture(
                    texture,
                    gsk::ScalingFilter::Linear,
                    &graphene::Rect::new(0.0, 0.0, widget.width() as f32, widget.height() as f32),
                );
            }
        }
    }
}

glib::wrapper! {
    pub struct ThumbPicture(ObjectSubclass<imp::ThumbPicture>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ThumbPicture {
    fn new() -> Self {
        let picture: Self = glib::Object::builder()
            .property("halign", gtk::Align::Center)
            .build();
        picture.set_size_request(THUMB_W, THUMB_H);
        picture
    }

    fn set_texture(&self, texture: Option<gdk::Texture>) {
        self.imp().texture.replace(texture);
        self.queue_draw();
    }
}

/// 項目1つの部品（枠の Box の中に、Overlay（絵＋印）と番号）
struct Parts {
    frame: gtk::Box,
    picture: ThumbPicture,
    badge: MarkBadge,
    label: gtk::Label,
}

impl Parts {
    fn new_widget() -> gtk::Box {
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 2);
        frame.add_css_class("mikurabe-thumb");
        let label = gtk::Label::new(None);
        label.add_css_class("caption");
        let overlay = gtk::Overlay::new();
        overlay.set_halign(gtk::Align::Center);
        overlay.set_child(Some(&ThumbPicture::new()));
        MarkBadge::attach(&overlay);
        frame.append(&overlay);
        frame.append(&label);
        frame
    }

    fn of(item: &gtk::ListItem) -> Option<Self> {
        let frame = item.child()?.downcast::<gtk::Box>().ok()?;
        let overlay = frame.first_child()?.downcast::<gtk::Overlay>().ok()?;
        let picture = overlay.child()?.downcast::<ThumbPicture>().ok()?;
        let badge = MarkBadge::of(&overlay)?;
        let label = frame.last_child()?.downcast::<gtk::Label>().ok()?;
        Some(Self {
            frame,
            picture,
            badge,
            label,
        })
    }
}

fn apply_frame(widget: &gtk::Box, part: FramePart) {
    let (in_range, first, last) = match part {
        FramePart::Outside => (false, false, false),
        FramePart::Only => (true, true, true),
        FramePart::First => (true, true, false),
        FramePart::Middle => (true, false, false),
        FramePart::Last => (true, false, true),
    };
    for (class, on) in [
        (CLASS_IN_RANGE, in_range),
        (CLASS_FIRST, first),
        (CLASS_LAST, last),
    ] {
        if on {
            widget.add_css_class(class);
        } else {
            widget.remove_css_class(class);
        }
    }
}

/// 全体の絵（`image` の大きさ）を、`target` の枠いっぱいに隠さず覆うように置く矩形（x, y, 幅, 高さ）。
/// はみ出す分は中央で切る（見本どおり、サムネイルは同じ大きさの枠）
fn cover_rect(image: (f32, f32), target: (f32, f32)) -> (f32, f32, f32, f32) {
    let scale = (target.0 / image.0).max(target.1 / image.1);
    let (w, h) = (image.0 * scale, image.1 * scale);
    ((target.0 - w) / 2.0, (target.1 - h) / 2.0, w, h)
}

/// サムネイルの小さな絵の状態
enum Thumb {
    /// まだ読んでいない
    Unloaded,
    /// 読めなかった（空のまま。番号だけ出る）
    Failed,
    Ready(gdk::Texture),
}

/// ListView の使い回しの部品から触るもの。部品は弱い参照でだけ持つ
struct Shared {
    files: Vec<gio::File>,
    /// 表示中の範囲（枠の元）
    range: RefCell<Range<usize>>,
    /// いま画面に付いている項目
    bound: RefCell<Vec<glib::WeakRef<gtk::ListItem>>>,
    thumbs: RefCell<Vec<Thumb>>,
    /// 画像ごとの印（項目の使い回しのとき、付け直す元）
    marks: RefCell<Vec<Option<Mark>>>,
    /// 読みたい項目。後から来たもの（いま見えているもの）から読む
    queue: RefCell<Vec<usize>>,
    loading: Cell<bool>,
}

impl Shared {
    fn bound_item(&self, index: usize) -> Option<gtk::ListItem> {
        self.bound
            .borrow()
            .iter()
            .filter_map(|weak| weak.upgrade())
            .find(|item| item.position() as usize == index)
    }

    fn bind(self: &Rc<Self>, item: &gtk::ListItem) {
        let index = item.position() as usize;
        let Some(parts) = Parts::of(item) else {
            return;
        };
        parts.label.set_text(&(index + 1).to_string());
        apply_frame(&parts.frame, frame_part(&self.range.borrow(), index));
        parts
            .badge
            .set(self.marks.borrow().get(index).copied().flatten());
        self.bound.borrow_mut().push(item.downgrade());
        // 部品は使い回しなので、前の項目の絵が残らないよう毎回入れなおす
        let state = match self.thumbs.borrow().get(index) {
            Some(Thumb::Ready(texture)) => Some(Some(texture.clone())),
            Some(Thumb::Failed) | None => Some(None),
            Some(Thumb::Unloaded) => None,
        };
        match state {
            Some(texture) => parts.picture.set_texture(texture),
            None => {
                parts.picture.set_texture(None);
                self.enqueue(index);
            }
        }
    }

    fn unbind(&self, item: &gtk::ListItem) {
        self.bound
            .borrow_mut()
            .retain(|weak| weak.upgrade().is_some_and(|other| &other != item));
    }

    fn refresh_frames(&self) {
        let range = self.range.borrow().clone();
        for item in self.bound.borrow().iter().filter_map(|w| w.upgrade()) {
            if let Some(parts) = Parts::of(&item) {
                apply_frame(&parts.frame, frame_part(&range, item.position() as usize));
            }
        }
    }

    fn enqueue(self: &Rc<Self>, index: usize) {
        let mut queue = self.queue.borrow_mut();
        if !queue.contains(&index) {
            queue.push(index);
        }
        drop(queue);
        self.kick();
    }

    /// 読み込みを始める（動いていなければ）。アイドルのときに1枚ずつ読む
    fn kick(self: &Rc<Self>) {
        if self.loading.replace(true) {
            return;
        }
        let shared = Rc::clone(self);
        let _ = glib::idle_add_local(move || shared.step());
    }

    /// 待っている中で、まだ画面に付いている最後の1つ（読み飛ばした分はそのまま捨てる。見えたらまた入る）
    fn next_visible(&self) -> Option<(usize, gtk::ListItem)> {
        loop {
            let index = self.queue.borrow_mut().pop()?;
            if !matches!(self.thumbs.borrow()[index], Thumb::Unloaded) {
                continue;
            }
            if let Some(item) = self.bound_item(index) {
                return Some((index, item));
            }
        }
    }

    /// 1枚読んで縮める。1回の呼び出しで読むのは1枚だけ（間に画面の描き直しが入る）
    fn step(self: &Rc<Self>) -> glib::ControlFlow {
        let Some((index, item)) = self.next_visible() else {
            self.loading.set(false);
            return glib::ControlFlow::Break;
        };
        let Some(widget) = item.child() else {
            return glib::ControlFlow::Continue;
        };
        // 窓にまだ載っていないとき（起動直後）は、少し待ってやりなおす
        let Some((renderer, scale)) = renderer_of(&widget) else {
            self.queue.borrow_mut().push(index);
            self.loading.set(false);
            let shared = Rc::clone(self);
            glib::timeout_add_local_once(Duration::from_millis(100), move || shared.kick());
            return glib::ControlFlow::Break;
        };
        let thumb = match load_thumbnail(&self.files[index], &renderer, scale) {
            Some(texture) => Thumb::Ready(texture),
            None => Thumb::Failed,
        };
        let texture = match &thumb {
            Thumb::Ready(texture) => Some(texture.clone()),
            _ => None,
        };
        self.thumbs.borrow_mut()[index] = thumb;
        // 読んでいる間に項目が使い回されていることがあるので、いまの付き先を探しなおす
        if let Some(parts) = self.bound_item(index).and_then(|item| Parts::of(&item)) {
            parts.picture.set_texture(texture);
        }
        glib::ControlFlow::Continue
    }
}

fn renderer_of(widget: &gtk::Widget) -> Option<(gsk::Renderer, f64)> {
    let native = widget.native()?;
    let renderer = native.renderer()?;
    let scale = native
        .surface()
        .map(|surface| surface.scale())
        .filter(|scale| *scale > 0.0)
        .unwrap_or(1.0);
    Some((renderer, scale))
}

/// 画像を読んで、帯の大きさ（物理ピクセル）の Texture に縮める。
/// 縮めるのは GPU（レンダラー）に任せる。読みだけは GTK の都合で窓のスレッドで行う
/// （`gdk::Texture::from_filename` は窓のスレッド以外から呼ぶと panic する）
fn load_thumbnail(file: &gio::File, renderer: &gsk::Renderer, scale: f64) -> Option<gdk::Texture> {
    let full = gdk::Texture::from_filename(file.path()?).ok()?;
    let target = (
        (f64::from(THUMB_W) * scale).round() as f32,
        (f64::from(THUMB_H) * scale).round() as f32,
    );
    let (x, y, w, h) = cover_rect((full.width() as f32, full.height() as f32), target);
    let snapshot = gtk::Snapshot::new();
    snapshot.append_scaled_texture(
        &full,
        gsk::ScalingFilter::Trilinear,
        &graphene::Rect::new(x, y, w, h),
    );
    let node = snapshot.to_node()?;
    Some(renderer.render_texture(
        node,
        Some(&graphene::Rect::new(0.0, 0.0, target.0, target.1)),
    ))
}

/// 下の帯。`widget()` を ToolbarView の bottom bar に置く
pub struct Strip {
    scroll: gtk::ScrolledWindow,
    list: gtk::ListView,
    shared: Rc<Shared>,
}

impl Strip {
    pub fn new(files: &[gio::File]) -> Self {
        let shared = Rc::new(Shared {
            files: files.to_vec(),
            range: RefCell::new(0..0),
            bound: RefCell::new(Vec::new()),
            thumbs: RefCell::new(files.iter().map(|_| Thumb::Unloaded).collect()),
            marks: RefCell::new(vec![None; files.len()]),
            queue: RefCell::new(Vec::new()),
            loading: Cell::new(false),
        });

        // モデルは位置が分かればよい。中身はファイル名（読み上げ・将来の検索用）
        let names: Vec<String> = files
            .iter()
            .map(|file| {
                file.basename()
                    .map(|name| name.display().to_string())
                    .unwrap_or_else(|| file.uri().to_string())
            })
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let model = gtk::NoSelection::new(Some(gtk::StringList::new(&names)));

        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, object| {
            if let Some(item) = object.downcast_ref::<gtk::ListItem>() {
                item.set_child(Some(&Parts::new_widget()));
            }
        });
        factory.connect_bind({
            let shared = Rc::clone(&shared);
            move |_, object| {
                if let Some(item) = object.downcast_ref::<gtk::ListItem>() {
                    shared.bind(item);
                }
            }
        });
        factory.connect_unbind({
            let shared = Rc::clone(&shared);
            move |_, object| {
                if let Some(item) = object.downcast_ref::<gtk::ListItem>() {
                    shared.unbind(item);
                }
            }
        });

        let list = gtk::ListView::new(Some(model), Some(factory));
        list.set_orientation(gtk::Orientation::Horizontal);
        list.set_single_click_activate(true);
        list.add_css_class("mikurabe-strip");

        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .min_content_height(BAR_HEIGHT)
            .build();
        Self {
            scroll,
            list,
            shared,
        }
    }

    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.scroll
    }

    /// 全部の画像の印を入れる（開いたとき。復元した印）
    pub fn set_marks(&self, marks: &[Option<Mark>]) {
        self.shared.marks.replace(marks.to_vec());
        for item in self
            .shared
            .bound
            .borrow()
            .iter()
            .filter_map(|w| w.upgrade())
        {
            if let Some(parts) = Parts::of(&item) {
                parts
                    .badge
                    .set(marks.get(item.position() as usize).copied().flatten());
            }
        }
    }

    /// 1枚の印が変わったとき。いま見えている項目なら、その場で付け直す
    pub fn set_mark(&self, index: usize, mark: Option<Mark>) {
        if let Some(slot) = self.shared.marks.borrow_mut().get_mut(index) {
            *slot = mark;
        }
        if let Some(parts) = self
            .shared
            .bound_item(index)
            .and_then(|item| Parts::of(&item))
        {
            parts.badge.set(mark);
        }
    }

    /// 項目（0 始まりの番号）が押されたとき
    pub fn connect_pick(&self, f: impl Fn(usize) + 'static) {
        self.list
            .connect_activate(move |_, position| f(position as usize));
    }

    /// 表示中の範囲を知らせる。枠を付けなおし、範囲が見えるように帯をスクロールする
    pub fn set_range(&self, range: Range<usize>) {
        self.shared.range.replace(range.clone());
        self.shared.refresh_frames();
        let adjustment = self.scroll.hadjustment();
        let (upper, page) = (adjustment.upper(), adjustment.page_size());
        let total = self.shared.files.len();
        if upper > 0.0 && total > 0 {
            // 項目の幅はどれも同じなので、全体の幅を枚数で割れば1つ分が出る
            let pitch = upper / total as f64;
            adjustment.set_value(scroll_offset(adjustment.value(), page, pitch, &range));
        } else {
            // まだ大きさが決まっていない（起動直後）。ListView に任せる
            self.list
                .scroll_to(range.start as u32, gtk::ListScrollFlags::NONE, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: (f32, f32, f32, f32), expected: (f32, f32, f32, f32)) {
        let pairs = [
            (actual.0, expected.0),
            (actual.1, expected.1),
            (actual.2, expected.2),
            (actual.3, expected.3),
        ];
        for (a, e) in pairs {
            assert!((a - e).abs() < 0.01, "{actual:?} != {expected:?}");
        }
    }

    #[test]
    fn cover_rect_fills_target_and_crops_center() {
        // 同じ比率ならそのまま
        close(
            cover_rect((400.0, 300.0), (120.0, 90.0)),
            (0.0, 0.0, 120.0, 90.0),
        );
        // 横長 → 高さに合わせ、左右を切る
        close(
            cover_rect((200.0, 100.0), (120.0, 90.0)),
            (-30.0, 0.0, 180.0, 90.0),
        );
        // 縦長 → 幅に合わせ、上下を切る
        close(
            cover_rect((100.0, 200.0), (120.0, 90.0)),
            (0.0, -75.0, 120.0, 240.0),
        );
    }
}
