//! 1マス分の絵を描く自作ウィジェット（ImageCanvas）。
//!
//! 倍率と位置は全マス共通の `ViewState`（`Rc<RefCell<_>>`）を読むだけで、自分では持たない。
//! 描く矩形は `ViewState::dest_rect` に任せ、ここはマスの外を切り抜いて描くだけにする。

use std::cell::RefCell;
use std::rc::Rc;

use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk, prelude::*};

use crate::view_state::{Size, ViewState};

/// 等倍の「画面1ピクセル」を論理ピクセルにするか物理ピクセルにするかは未決（design.md 未決事項7）。
/// 単位3は Fit だけなので値は効かない。等倍を作る単位5で決める。
/// 操作（sync.rs）も同じ値で計算しないと、描く位置と操作の位置がずれる
pub const SCALE_FACTOR: f64 = 1.0;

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
            // borrow はこの1行の間だけ（GTK を呼ぶ前に手放す。mvp.md「同期の核」）
            let rect = view.borrow().dest_rect(cell, image, SCALE_FACTOR);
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
            // 拡大時の Nearest への切りかえは単位5（等倍）で足す
            snapshot.append_scaled_texture(
                texture,
                gsk::ScalingFilter::Trilinear,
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

    /// マスの大きさと画像の寸法。操作の計算（zoom_at・pan）に渡す
    pub fn geometry(&self) -> Option<(Size, Size)> {
        let texture = self.imp().texture.borrow();
        let texture = texture.as_ref()?;
        Some((
            Size::new(f64::from(self.width()), f64::from(self.height())),
            Size::new(f64::from(texture.width()), f64::from(texture.height())),
        ))
    }
}
