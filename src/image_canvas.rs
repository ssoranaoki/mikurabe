//! 1マス分の絵を描く自作ウィジェット（ImageCanvas）。
//!
//! 倍率と位置は全マス共通の `ViewState`（`Rc<RefCell<_>>`）を読むだけで、自分では持たない。
//! 描く矩形は `ViewState::dest_rect` に任せ、ここはマスの外を切り抜いて描くだけにする。

use std::cell::RefCell;
use std::rc::Rc;

use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, prelude::*};

use crate::view_state::{Size, ViewState};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct ImageCanvas {
        pub texture: RefCell<Option<gdk::Texture>>,
        pub view: RefCell<Option<Rc<RefCell<ViewState>>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ImageCanvas {
        const NAME: &'static str = "MikurabeImageCanvas";
        type Type = super::ImageCanvas;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for ImageCanvas {}

    impl WidgetImpl for ImageCanvas {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let texture = self.texture.borrow();
            let view = self.view.borrow();
            let (Some(texture), Some(view)) = (texture.as_ref(), view.as_ref()) else {
                return;
            };
            let cell = Size::new(f64::from(widget.width()), f64::from(widget.height()));
            let image = Size::new(f64::from(texture.width()), f64::from(texture.height()));
            let scale_factor = widget.device_scale();
            // borrow はこの文の間だけ（GTK を呼ぶ前に手放す。mvp.md「同期の核」）
            let (rect, shows_pixels) = {
                let vs = view.borrow();
                (
                    vs.dest_rect(cell, image, scale_factor),
                    vs.shows_pixels(cell, image, scale_factor),
                )
            };
            if rect.width <= 0.0 || rect.height <= 0.0 {
                return;
            }

            // 拡大するとマスからはみ出すので、マスの外は切り抜く
            snapshot.push_clip(&graphene::Rect::new(
                0.0,
                0.0,
                cell.width as f32,
                cell.height as f32,
            ));
            // 等倍とそれより拡大したときはピクセルの角が見えるよう Nearest、縮小は Trilinear（mvp.md）
            let filter = if shows_pixels {
                gsk::ScalingFilter::Nearest
            } else {
                gsk::ScalingFilter::Trilinear
            };
            snapshot.append_scaled_texture(
                texture,
                filter,
                &graphene::Rect::new(
                    rect.x as f32,
                    rect.y as f32,
                    rect.width as f32,
                    rect.height as f32,
                ),
            );
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    pub struct ImageCanvas(ObjectSubclass<imp::ImageCanvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ImageCanvas {
    /// `view` は全マスで共有する ViewState の clone を渡す
    pub fn new(texture: gdk::Texture, view: Rc<RefCell<ViewState>>) -> Self {
        let canvas: Self = glib::Object::builder()
            .property("hexpand", true)
            .property("vexpand", true)
            .build();
        canvas.imp().texture.replace(Some(texture));
        canvas.imp().view.replace(Some(view));
        canvas
    }

    /// マスの大きさ・画像の寸法・画面の単位1つの物理ピクセル数。操作の計算（zoom_at・pan）に渡す。
    /// 描くとき（snapshot）と同じ値を使わないと、描く位置と操作の位置がずれる
    pub fn geometry(&self) -> Option<(Size, Size, f64)> {
        let texture = self.imp().texture.borrow();
        let texture = texture.as_ref()?;
        Some((
            Size::new(f64::from(self.width()), f64::from(self.height())),
            Size::new(f64::from(texture.width()), f64::from(texture.height())),
            self.device_scale(),
        ))
    }

    /// 画面の単位（論理ピクセル）1つが物理ピクセルいくつか。等倍は物理ピクセル1つに合わせる（2026-12-05 決定）。
    /// 分数スケール（125% など）も拾えるよう、整数の `scale_factor()` ではなく surface の `scale()`（GDK 4.12〜）を使う。
    /// まだ窓に載っていない（surface が無い）ときは整数の値で代える
    fn device_scale(&self) -> f64 {
        self.native()
            .and_then(|native| native.surface())
            .map(|surface| surface.scale())
            .filter(|scale| *scale > 0.0)
            .unwrap_or_else(|| f64::from(self.scale_factor()))
    }
}
