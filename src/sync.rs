//! ズーム・移動の同期（単位4）と、等倍の切りかえ（単位5）。
//!
//! どのマスで操作しても、共有の ViewState を `ViewSync::update_view` の1か所で書きかえ、
//! 全マスの描き直しと、倍率ラベル・1:1 トグルの更新をする（mvp.md「同期の核」）。

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::{gdk, glib, prelude::*};

use crate::image_canvas::ImageCanvas;
use crate::input::{self, DragTracker, PinchTracker, ScrollUnit};
use crate::view_state::{Point, Size, ViewState};

/// 共有の ViewState と、変わったら知らせる先（全マス・倍率ラベル・1:1 トグル）。
///
/// 各マスの操作の closure がこれを Rc で持つ。こちらからマスやラベルへは弱い参照にして、
/// 「マス → closure → ViewSync → マス」の参照の輪を作らない
pub struct ViewSync {
    view: Rc<RefCell<ViewState>>,
    canvases: RefCell<Vec<glib::WeakRef<ImageCanvas>>>,
    zoom_label: glib::WeakRef<gtk::MenuButton>,
    one_to_one: glib::WeakRef<gtk::ToggleButton>,
}

impl ViewSync {
    pub fn new(
        view: Rc<RefCell<ViewState>>,
        zoom_label: &gtk::MenuButton,
        one_to_one: &gtk::ToggleButton,
    ) -> Rc<Self> {
        let sync = Rc::new(Self {
            view,
            canvases: RefCell::new(Vec::new()),
            zoom_label: zoom_label.downgrade(),
            one_to_one: one_to_one.downgrade(),
        });
        sync.refresh();
        sync.bind_one_to_one(one_to_one);
        sync
    }

    /// 1:1 トグルを押したら Fit ↔ OneToOne を切りかえる（center は変えない）。
    /// refresh がトグルを ViewState に合わせて書きかえたときも toggled が来るが、
    /// `toggle_request` が None を返すので update_view は呼ばれず、輪にならない
    fn bind_one_to_one(self: &Rc<Self>, button: &gtk::ToggleButton) {
        let sync = Rc::clone(self);
        button.connect_toggled(move |button| {
            let current = sync.view.borrow().mode;
            if let Some(mode) = input::toggle_request(current, button.is_active()) {
                sync.update_view(|vs| vs.set_mode(mode));
            }
        });
    }

    /// 窓の surface の scale（分数スケールを含む）が変わったら描き直す。
    /// 等倍は物理ピクセルに合わせるので、別の倍率の画面へ窓を移すと描く大きさが変わる
    pub fn watch_scale(self: &Rc<Self>, window: &impl IsA<gtk::Native>) {
        let sync = Rc::clone(self);
        window.as_ref().connect_realize(move |widget| {
            let Some(surface) = widget.native().and_then(|native| native.surface()) else {
                return;
            };
            let sync = Rc::clone(&sync);
            surface.connect_scale_notify(move |_| sync.refresh());
        });
    }

    /// マスに渡す共有の ViewState（読むだけに使う）
    pub fn view(&self) -> Rc<RefCell<ViewState>> {
        Rc::clone(&self.view)
    }

    /// ViewState を書きかえる唯一の入口。
    /// borrow_mut は `f` の間だけにし、手放してから GTK を呼ぶ（snapshot の borrow とぶつけない）
    pub fn update_view(&self, f: impl FnOnce(&mut ViewState)) {
        {
            let mut vs = self.view.borrow_mut();
            f(&mut vs);
        }
        self.refresh();
    }

    /// 全マスを描き直し、倍率ラベルと 1:1 トグルを今の値にする。
    /// ViewState の borrow は値を読む文の間だけにし、GTK を呼ぶ前に手放す
    /// （トグルを書きかえると toggled シグナルの中でまた borrow するため）
    fn refresh(&self) {
        let (label, active) = {
            let vs = self.view.borrow();
            (input::zoom_label(&vs), input::toggle_active(vs.mode))
        };
        for canvas in self.canvases.borrow().iter() {
            if let Some(canvas) = canvas.upgrade() {
                canvas.queue_draw();
            }
        }
        if let Some(button) = self.zoom_label.upgrade() {
            button.set_label(&label);
        }
        // 1:1 中のホイール・ピンチ（Fit に切りかわる）や 0 キーでも、押された見た目を合わせる
        // （if let の && つなぎは Rust 1.88 から。rust-version 1.85 に合わせて filter で書く）
        if let Some(button) = self
            .one_to_one
            .upgrade()
            .filter(|button| button.is_active() != active)
        {
            button.set_active(active);
        }
    }

    /// 登録済みのマスを全部外す。グリッドを組みかえるとき、古いマスを捨てる前に呼ぶ
    /// （操作の closure はマスと一緒に捨てられるので、ここの弱い参照を消せば古いマスは残らない）
    pub fn clear_canvases(&self) {
        self.canvases.borrow_mut().clear();
    }

    /// マスを同期に加え、ホイール・ドラッグ・ピンチの操作を付ける
    pub fn attach(self: &Rc<Self>, canvas: &ImageCanvas) {
        self.canvases.borrow_mut().push(canvas.downgrade());
        canvas.set_cursor_from_name(Some("grab"));
        self.add_scroll_zoom(canvas);
        self.add_drag_pan(canvas);
        self.add_pinch_zoom(canvas);
    }

    /// ホイール（滑らかスクロールも）: カーソルの位置を中心にズーム
    fn add_scroll_zoom(self: &Rc<Self>, canvas: &ImageCanvas) {
        // scroll シグナルはカーソルの位置を渡さないので、motion で覚えておく
        let pointer: Rc<Cell<Option<Point>>> = Rc::new(Cell::new(None));
        let motion = gtk::EventControllerMotion::new();
        motion.connect_enter({
            let pointer = Rc::clone(&pointer);
            move |_, x, y| pointer.set(Some(Point::new(x, y)))
        });
        motion.connect_motion({
            let pointer = Rc::clone(&pointer);
            move |_, x, y| pointer.set(Some(Point::new(x, y)))
        });
        motion.connect_leave({
            let pointer = Rc::clone(&pointer);
            move |_| pointer.set(None)
        });
        canvas.add_controller(motion);

        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let sync = Rc::clone(self);
        let weak_canvas = canvas.downgrade();
        scroll.connect_scroll(move |controller, _dx, dy| {
            let Some(canvas) = weak_canvas.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let Some((cell, image, scale_factor)) = canvas.geometry() else {
                return glib::Propagation::Proceed;
            };
            let unit = match controller.unit() {
                gdk::ScrollUnit::Surface => ScrollUnit::Surface,
                _ => ScrollUnit::Wheel,
            };
            let factor = input::scroll_zoom_factor(dy, unit);
            let at = pointer
                .get()
                .unwrap_or(Point::new(cell.width / 2.0, cell.height / 2.0));
            sync.update_view(|vs| vs.zoom_at(factor, at, cell, image, scale_factor));
            glib::Propagation::Stop
        });
        canvas.add_controller(scroll);
    }

    /// ドラッグ: 移動。量は操作しているマスの描いた矩形の大きさで割合に直す（design.md）
    fn add_drag_pan(self: &Rc<Self>, canvas: &ImageCanvas) {
        let drag = gtk::GestureDrag::new();
        let tracker = Rc::new(Cell::new(DragTracker::default()));

        drag.connect_drag_begin({
            let tracker = Rc::clone(&tracker);
            let weak_canvas = canvas.downgrade();
            move |_, _, _| {
                let mut t = tracker.get();
                t.begin();
                tracker.set(t);
                if let Some(canvas) = weak_canvas.upgrade() {
                    canvas.set_cursor_from_name(Some("grabbing"));
                }
            }
        });
        drag.connect_drag_update({
            let tracker = Rc::clone(&tracker);
            let weak_canvas = canvas.downgrade();
            let sync = Rc::clone(self);
            move |_, offset_x, offset_y| {
                let mut t = tracker.get();
                let (dx, dy) = t.delta((offset_x, offset_y));
                tracker.set(t);
                let Some(canvas) = weak_canvas.upgrade() else {
                    return;
                };
                let Some((cell, image, scale_factor)) = canvas.geometry() else {
                    return;
                };
                sync.update_view(|vs| {
                    let drawn = vs.dest_rect(cell, image, scale_factor);
                    vs.pan(dx, dy, Size::new(drawn.width, drawn.height));
                });
            }
        });
        drag.connect_drag_end({
            let weak_canvas = canvas.downgrade();
            move |_, _, _| {
                if let Some(canvas) = weak_canvas.upgrade() {
                    canvas.set_cursor_from_name(Some("grab"));
                }
            }
        });
        canvas.add_controller(drag);
    }

    /// ピンチ（タッチパッド・タッチ画面）: 指の真ん中を中心にズーム
    fn add_pinch_zoom(self: &Rc<Self>, canvas: &ImageCanvas) {
        let pinch = gtk::GestureZoom::new();
        let tracker = Rc::new(Cell::new(PinchTracker::default()));

        pinch.connect_begin({
            let tracker = Rc::clone(&tracker);
            move |_, _| {
                let mut t = tracker.get();
                t.begin();
                tracker.set(t);
            }
        });
        pinch.connect_scale_changed({
            let tracker = Rc::clone(&tracker);
            let weak_canvas = canvas.downgrade();
            let sync = Rc::clone(self);
            move |gesture, scale| {
                let mut t = tracker.get();
                let factor = t.factor(scale);
                tracker.set(t);
                let Some(canvas) = weak_canvas.upgrade() else {
                    return;
                };
                let Some((cell, image, scale_factor)) = canvas.geometry() else {
                    return;
                };
                let at = gesture
                    .bounding_box_center()
                    .map(|(x, y)| Point::new(x, y))
                    .unwrap_or(Point::new(cell.width / 2.0, cell.height / 2.0));
                sync.update_view(|vs| vs.zoom_at(factor, at, cell, image, scale_factor));
            }
        });
        canvas.add_controller(pinch);
    }

    /// 窓に付けるキー操作: 0（テンキーの 0 も）で Fit に戻す、1（テンキーの 1 も）で等倍と入れかえる
    pub fn shortcuts(self: &Rc<Self>) -> gtk::ShortcutController {
        let controller = gtk::ShortcutController::new();
        let sync = Rc::clone(self);
        let reset = gtk::CallbackAction::new(move |_, _| {
            sync.update_view(ViewState::reset);
            glib::Propagation::Stop
        });
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("0|KP_0"),
            Some(reset),
        ));
        let sync = Rc::clone(self);
        let toggle = gtk::CallbackAction::new(move |_, _| {
            sync.update_view(ViewState::toggle_mode);
            glib::Propagation::Stop
        });
        controller.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("1|KP_1"),
            Some(toggle),
        ));
        controller
    }
}
