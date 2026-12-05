//! 操作の量（ホイール・ドラッグ・ピンチ）を、ViewState に渡す値へ直す計算。
//!
//! GTK には依存しない。GTK から受け取った数を、ここで倍率や移動量に直してから
//! `ViewState::zoom_at` / `ViewState::pan` に渡す（mvp.md 単位4「テスト」）。

use crate::view_state::{Mode, ViewState};

/// ホイール1刻みでの倍率（案）。上へ回すと 1.2 倍、下へ回すと 1/1.2 倍
pub const WHEEL_STEP_FACTOR: f64 = 1.2;

/// 滑らかスクロール（タッチパッドの2本指など）で、何ピクセル動かしたら1刻みとみなすか（案）
pub const SURFACE_PIXELS_PER_STEP: f64 = 30.0;

/// スクロール量の単位（gdk::ScrollUnit に対応させる）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollUnit {
    /// 1.0 = ホイール1刻み
    Wheel,
    /// 画面の論理ピクセル（滑らかスクロール）
    Surface,
}

/// 縦のスクロール量 `dy`（下が正）を、ズームの倍率に直す。
/// 上へ回す（dy が負）と拡大、下へ回すと縮小。量に比例して指数で効くので、
/// 小刻みな滑らかスクロールを足し合わせても、同じ量のホイールと同じ倍率になる
pub fn scroll_zoom_factor(dy: f64, unit: ScrollUnit) -> f64 {
    let steps = match unit {
        ScrollUnit::Wheel => dy,
        ScrollUnit::Surface => dy / SURFACE_PIXELS_PER_STEP,
    };
    if !steps.is_finite() {
        return 1.0;
    }
    WHEEL_STEP_FACTOR.powf(-steps)
}

/// ドラッグの「始めからの合計の量」を「前回からの量」に直す。
/// GestureDrag の drag-update は始めた点からの合計を渡すので、pan に足すには差が要る
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct DragTracker {
    last: (f64, f64),
}

impl DragTracker {
    /// ドラッグを始めたとき
    pub fn begin(&mut self) {
        self.last = (0.0, 0.0);
    }

    /// 始めからの合計 `offset` を受け取り、前回からの量を返す
    pub fn delta(&mut self, offset: (f64, f64)) -> (f64, f64) {
        let d = (offset.0 - self.last.0, offset.1 - self.last.1);
        self.last = offset;
        d
    }
}

/// ピンチの「始めからの倍率」を「前回からの倍率」に直す。
/// GestureZoom の scale-changed は始めを 1.0 とした倍率を渡すので、zoom_at に掛けるには比が要る
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PinchTracker {
    last_scale: f64,
}

impl Default for PinchTracker {
    fn default() -> Self {
        Self { last_scale: 1.0 }
    }
}

impl PinchTracker {
    /// ピンチを始めたとき
    pub fn begin(&mut self) {
        self.last_scale = 1.0;
    }

    /// 始めからの倍率 `scale` を受け取り、前回からの倍率を返す。おかしな値なら 1.0（何もしない）
    pub fn factor(&mut self, scale: f64) -> f64 {
        if !(scale.is_finite() && scale > 0.0) {
            return 1.0;
        }
        let f = scale / self.last_scale;
        self.last_scale = scale;
        f
    }
}

/// ヘッダーバーの倍率ラベル（案: Fit を 100% とした倍率。design.md 未決事項5）。
/// 等倍のときは画像ごとに倍率が違うので「1:1」と出す
pub fn zoom_label(view: &ViewState) -> String {
    match view.mode {
        Mode::Fit => format!("{:.0}%", view.zoom * 100.0),
        Mode::OneToOne => "1:1".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-9;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < EPS
    }

    #[test]
    fn wheel_up_zooms_in_and_down_zooms_out() {
        assert!(approx(scroll_zoom_factor(-1.0, ScrollUnit::Wheel), 1.2));
        assert!(approx(
            scroll_zoom_factor(1.0, ScrollUnit::Wheel),
            1.0 / 1.2
        ));
        assert!(approx(scroll_zoom_factor(0.0, ScrollUnit::Wheel), 1.0));
        assert!(approx(scroll_zoom_factor(f64::NAN, ScrollUnit::Wheel), 1.0));
    }

    #[test]
    fn smooth_scroll_adds_up_to_wheel_steps() {
        // 30 ピクセルを 10 回に分けて動かすと、ホイール1刻みと同じ倍率になる
        let mut total = 1.0;
        for _ in 0..10 {
            total *= scroll_zoom_factor(-3.0, ScrollUnit::Surface);
        }
        assert!(approx(total, scroll_zoom_factor(-1.0, ScrollUnit::Wheel)));
    }

    #[test]
    fn drag_tracker_returns_difference_from_last_update() {
        let mut t = DragTracker::default();
        t.begin();
        assert_eq!(t.delta((10.0, -5.0)), (10.0, -5.0));
        assert_eq!(t.delta((15.0, -5.0)), (5.0, 0.0));
        // 次のドラッグは 0 から数え直す
        t.begin();
        assert_eq!(t.delta((2.0, 3.0)), (2.0, 3.0));
    }

    #[test]
    fn pinch_tracker_returns_ratio_from_last_update() {
        let mut t = PinchTracker::default();
        t.begin();
        assert!(approx(t.factor(1.5), 1.5));
        assert!(approx(t.factor(3.0), 2.0));
        assert!(approx(t.factor(0.0), 1.0));
        t.begin();
        assert!(approx(t.factor(0.5), 0.5));
    }

    #[test]
    fn zoom_label_is_percent_of_fit() {
        let mut vs = ViewState::default();
        assert_eq!(zoom_label(&vs), "100%");
        vs.zoom = 2.4;
        assert_eq!(zoom_label(&vs), "240%");
        vs.mode = Mode::OneToOne;
        assert_eq!(zoom_label(&vs), "1:1");
    }
}
