//! 共通の表示状態（ViewState）と、描く位置の計算。
//!
//! GTK・glib には依存しない。全マスがこの状態を1つだけ共有し、
//! 各マスは `dest_rect` の結果どおりに画像を描くだけにする（docs/design.md「設計の芯」）。
//!
//! 座標の約束:
//! - マス（枠）の座標は、マスの左上を (0, 0) とする画面の単位（GTK の論理ピクセル）
//! - `center` は画像に対する割合。画像の左上が (0, 0)、右下が (1, 1)
//! - `scale_factor` は「画面の単位1つが物理ピクセルいくつか」。等倍（1:1）は
//!   「画像1ピクセル＝画面の物理ピクセル1つ」と決めた（2026-12-05、design.md 未決事項7）。
//!   呼ぶ側が GDK の surface の scale（分数スケールなら 1.25 など）を渡す

/// zoom の下限（案）。Fit の 25%。倍率メニューの最小（25%）に合わせた
pub const ZOOM_MIN: f64 = 0.25;
/// zoom の上限（案）。Fit の 128 倍。大きい画像を小さなマスで等倍より先まで拡大できるように広めに取った
pub const ZOOM_MAX: f64 = 128.0;

/// 大きさ（幅・高さ）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }

    fn is_empty(self) -> bool {
        !(self.width > 0.0 && self.height > 0.0)
    }
}

/// マスの中の点
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// マスの中で画像を描く矩形（左上と大きさ）。マスからはみ出すことがある（切り抜きは描く側で行う）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// 表示のしかた
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 枠に収まる大きさ × zoom で描く
    Fit,
    /// 画像1ピクセル = 画面1ピクセルで描く（zoom は使わない）
    OneToOne,
}

/// 全マスで共有する表示状態
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewState {
    pub mode: Mode,
    /// Fit のときの倍率。1.0 = 枠に収まる大きさ
    pub zoom: f64,
    /// マスの中心に来る画像上の点（割合）
    pub center: (f64, f64),
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            mode: Mode::Fit,
            zoom: 1.0,
            center: (0.5, 0.5),
        }
    }
}

/// 枠に収まる大きさにするときの倍率（画像1ピクセルが画面の単位いくつになるか）
fn fit_scale(view: Size, image: Size) -> f64 {
    (view.width / image.width).min(view.height / image.height)
}

impl ViewState {
    /// 画像1ピクセルが、マスの中で画面の単位いくつになるか
    pub fn scale(&self, view: Size, image: Size, scale_factor: f64) -> f64 {
        match self.mode {
            Mode::Fit => fit_scale(view, image) * self.zoom,
            Mode::OneToOne => 1.0 / scale_factor,
        }
    }

    /// 画像1ピクセルが、画面の物理ピクセルいくつになるか
    pub fn device_pixels_per_image_pixel(&self, view: Size, image: Size, scale_factor: f64) -> f64 {
        self.scale(view, image, scale_factor) * scale_factor
    }

    /// 画像のピクセルをそのまま見せる（拡大の補間をしない）か。
    /// 画像1ピクセルが物理ピクセル1つ以上になるとき（等倍とそれより拡大したとき）に true（mvp.md「拡大の描き方」）。
    /// 等倍の計算 `1 / s * s` が浮動小数点でわずかに 1 を下回っても true になるよう、少し余裕を持たせる
    pub fn shows_pixels(&self, view: Size, image: Size, scale_factor: f64) -> bool {
        self.device_pixels_per_image_pixel(view, image, scale_factor) >= 1.0 - 1e-6
    }

    /// マスのどこに、どの大きさで画像を描くか。
    /// `center` の点がマスの中心に来るように置く。マスか画像の大きさが 0 なら大きさ 0 の矩形を返す
    pub fn dest_rect(&self, view: Size, image: Size, scale_factor: f64) -> Rect {
        if view.is_empty() || image.is_empty() || scale_factor <= 0.0 {
            return Rect {
                x: view.width / 2.0,
                y: view.height / 2.0,
                width: 0.0,
                height: 0.0,
            };
        }
        let s = self.scale(view, image, scale_factor);
        let width = image.width * s;
        let height = image.height * s;
        Rect {
            x: view.width / 2.0 - self.center.0 * width,
            y: view.height / 2.0 - self.center.1 * height,
            width,
            height,
        }
    }

    /// 指した点（マスの中の座標）の下にある画像の場所が動かないように、倍率を `factor` 倍にする。
    ///
    /// OneToOne のときは（案）、指した画像の今の見かけの大きさを Fit の zoom に直してから Fit に切りかえ、
    /// そこから `factor` 倍にする。等倍から続けて拡大・縮小できるようにするため
    pub fn zoom_at(
        &mut self,
        factor: f64,
        point: Point,
        view: Size,
        image: Size,
        scale_factor: f64,
    ) {
        if view.is_empty()
            || image.is_empty()
            || scale_factor <= 0.0
            || factor.is_nan()
            || factor <= 0.0
        {
            return;
        }
        let before = self.dest_rect(view, image, scale_factor);
        // 指した点の下の画像の場所（割合）
        let u = (point.x - before.x) / before.width;
        let v = (point.y - before.y) / before.height;

        let current_zoom = self.scale(view, image, scale_factor) / fit_scale(view, image);
        self.mode = Mode::Fit;
        self.zoom = (current_zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);

        let after = self.dest_rect(view, image, scale_factor);
        // x0' + u * w' = point.x かつ x0' = view.w / 2 - cx' * w' から cx' を求める
        let cx = (view.width / 2.0 - point.x) / after.width + u;
        let cy = (view.height / 2.0 - point.y) / after.height + v;
        self.set_center(cx, cy);
    }

    /// 画面のドラッグ量（画面の単位）を割合に直して center を動かす。
    /// `drawn` は操作したマスの画像の見かけの大きさ（`dest_rect` の幅・高さ）。
    /// 右へドラッグすると画像が右へ動く＝中心に来る点は左へずれる
    pub fn pan(&mut self, dx: f64, dy: f64, drawn: Size) {
        if drawn.is_empty() {
            return;
        }
        self.set_center(
            self.center.0 - dx / drawn.width,
            self.center.1 - dy / drawn.height,
        );
    }

    /// Fit と OneToOne を切りかえる。center と zoom は変えない
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// Fit と OneToOne を入れかえる（キーの 1）。center と zoom は変えない
    pub fn toggle_mode(&mut self) {
        self.set_mode(match self.mode {
            Mode::Fit => Mode::OneToOne,
            Mode::OneToOne => Mode::Fit,
        });
    }

    /// Fit に戻す（zoom 1.0、画像の真ん中）
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// center を 0.0〜1.0 に収めて設定する（案: 画像の端がマスの中心まで来たら止まる）
    fn set_center(&mut self, x: f64, y: f64) {
        self.center = (clamp_unit(x), clamp_unit(y));
    }
}

fn clamp_unit(v: f64) -> f64 {
    if v.is_nan() { 0.5 } else { v.clamp(0.0, 1.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-9;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < EPS
    }

    /// 割合 (u, v) の画像上の点が、マスのどこに描かれるか
    fn screen_pos(r: Rect, u: f64, v: f64) -> (f64, f64) {
        (r.x + u * r.width, r.y + v * r.height)
    }

    #[test]
    fn same_center_lands_on_same_place_for_different_sizes() {
        let view = Size::new(400.0, 300.0);
        let big = Size::new(1000.0, 1000.0);
        let small = Size::new(500.0, 500.0);
        let vs = ViewState {
            mode: Mode::Fit,
            zoom: 3.0,
            center: (0.3, 0.7),
        };
        let rb = vs.dest_rect(view, big, 1.0);
        let rs = vs.dest_rect(view, small, 1.0);
        assert_eq!(rb, rs);
        // center の点はマスの中心に来る
        let (x, y) = screen_pos(rb, 0.3, 0.7);
        assert!(approx(x, 200.0) && approx(y, 150.0));
        // 別の点（右下の角）も同じ場所
        let pb = screen_pos(rb, 1.0, 1.0);
        let ps = screen_pos(rs, 1.0, 1.0);
        assert!(approx(pb.0, ps.0) && approx(pb.1, ps.1));
    }

    #[test]
    fn fit_zoom_one_fits_inside_view() {
        let view = Size::new(400.0, 300.0);
        let image = Size::new(800.0, 400.0);
        let r = ViewState::default().dest_rect(view, image, 1.0);
        assert!(approx(r.width, 400.0) && approx(r.height, 200.0));
        assert!(approx(r.x, 0.0) && approx(r.y, 50.0));
    }

    #[test]
    fn zoom_at_keeps_pointed_spot_still() {
        let view = Size::new(400.0, 300.0);
        let image = Size::new(1000.0, 800.0);
        let mut vs = ViewState {
            mode: Mode::Fit,
            zoom: 2.0,
            center: (0.5, 0.5),
        };
        let p = Point::new(250.0, 120.0);
        let before = vs.dest_rect(view, image, 1.0);
        let u = (p.x - before.x) / before.width;
        let v = (p.y - before.y) / before.height;

        vs.zoom_at(1.5, p, view, image, 1.0);
        assert!(approx(vs.zoom, 3.0));
        let after = vs.dest_rect(view, image, 1.0);
        let (x, y) = screen_pos(after, u, v);
        assert!(approx(x, p.x) && approx(y, p.y), "({x}, {y})");

        // 縮小でも動かない
        vs.zoom_at(0.5, p, view, image, 1.0);
        let after = vs.dest_rect(view, image, 1.0);
        let (x, y) = screen_pos(after, u, v);
        assert!(approx(x, p.x) && approx(y, p.y), "({x}, {y})");
    }

    #[test]
    fn zoom_at_from_one_to_one_continues_from_current_size() {
        let view = Size::new(400.0, 300.0);
        let image = Size::new(1200.0, 900.0); // Fit の倍率は 1/3
        let mut vs = ViewState {
            mode: Mode::OneToOne,
            zoom: 1.0,
            center: (0.5, 0.5),
        };
        let p = Point::new(200.0, 150.0);
        vs.zoom_at(2.0, p, view, image, 1.0);
        assert_eq!(vs.mode, Mode::Fit);
        // 等倍（Fit の 3 倍）の 2 倍
        assert!(approx(vs.zoom, 6.0));
        let r = vs.dest_rect(view, image, 1.0);
        assert!(approx(r.width, 2400.0));
    }

    #[test]
    fn zoom_is_clamped() {
        let view = Size::new(400.0, 300.0);
        let image = Size::new(400.0, 300.0);
        let mut vs = ViewState::default();
        let p = Point::new(200.0, 150.0);
        vs.zoom_at(1000.0, p, view, image, 1.0);
        assert!(approx(vs.zoom, ZOOM_MAX));
        vs.zoom_at(1e-6, p, view, image, 1.0);
        assert!(approx(vs.zoom, ZOOM_MIN));
    }

    #[test]
    fn switching_mode_keeps_center() {
        let mut vs = ViewState {
            mode: Mode::Fit,
            zoom: 2.5,
            center: (0.2, 0.9),
        };
        vs.set_mode(Mode::OneToOne);
        assert_eq!(vs.center, (0.2, 0.9));
        vs.set_mode(Mode::Fit);
        assert_eq!(vs.center, (0.2, 0.9));
        assert!(approx(vs.zoom, 2.5));

        // 切りかえても、center の点はマスの中心に残る
        let view = Size::new(400.0, 300.0);
        let image = Size::new(2000.0, 1000.0);
        for mode in [Mode::Fit, Mode::OneToOne] {
            vs.set_mode(mode);
            let (x, y) = screen_pos(vs.dest_rect(view, image, 1.0), 0.2, 0.9);
            assert!(approx(x, 200.0) && approx(y, 150.0));
        }
    }

    #[test]
    fn toggle_mode_round_trip_keeps_center_and_zoom() {
        let mut vs = ViewState {
            mode: Mode::Fit,
            zoom: 3.0,
            center: (0.25, 0.75),
        };
        vs.toggle_mode();
        assert_eq!(vs.mode, Mode::OneToOne);
        vs.toggle_mode();
        assert_eq!(
            vs,
            ViewState {
                mode: Mode::Fit,
                zoom: 3.0,
                center: (0.25, 0.75),
            }
        );
    }

    #[test]
    fn one_to_one_is_one_image_pixel_per_device_pixel() {
        let view = Size::new(400.0, 300.0);
        let image = Size::new(1000.0, 800.0);
        let vs = ViewState {
            mode: Mode::OneToOne,
            ..ViewState::default()
        };
        // 分数スケール（1.25・1.5・1.75）でも物理ピクセル1つ
        for sf in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
            let ratio = vs.device_pixels_per_image_pixel(view, image, sf);
            assert!((ratio - 1.0).abs() < 1e-9, "sf {sf}: {ratio}");
            assert!(vs.shows_pixels(view, image, sf), "sf {sf}");
        }
    }

    #[test]
    fn pixels_are_shown_only_when_magnified() {
        let view = Size::new(400.0, 300.0);
        let image = Size::new(1000.0, 800.0); // Fit の倍率は 0.375
        let mut vs = ViewState::default();
        // Fit のまま（縮小）は補間する
        assert!(!vs.shows_pixels(view, image, 1.0));
        // HiDPI 2 では Fit 0.375 は物理ピクセルで 0.75。まだ縮小
        assert!(!vs.shows_pixels(view, image, 2.0));
        // 物理ピクセルで 1 を超えるまで拡大すると、ピクセルを見せる
        vs.zoom = 3.0; // 0.375 * 3 = 1.125
        assert!(vs.shows_pixels(view, image, 1.0));
        vs.zoom = 2.0; // 0.75 物理ピクセル（sf 1）、1.5（sf 2）
        assert!(!vs.shows_pixels(view, image, 1.0));
        assert!(vs.shows_pixels(view, image, 2.0));
    }

    #[test]
    fn one_to_one_is_one_image_pixel_per_screen_pixel() {
        let view = Size::new(400.0, 300.0);
        let vs = ViewState {
            mode: Mode::OneToOne,
            zoom: 7.0, // OneToOne では使わない
            center: (0.5, 0.5),
        };
        for image in [Size::new(1000.0, 1000.0), Size::new(123.0, 45.0)] {
            let r = vs.dest_rect(view, image, 1.0);
            assert!(approx(r.width, image.width) && approx(r.height, image.height));
        }
        // scale_factor 2（物理ピクセルで等倍にする場合）は画面の単位で半分
        let r = vs.dest_rect(view, Size::new(1000.0, 1000.0), 2.0);
        assert!(approx(r.width, 500.0));
    }

    #[test]
    fn pan_converts_screen_pixels_to_fraction() {
        let mut vs = ViewState::default();
        // 見かけ 800x400 の画像を右へ 80、上へ 40 ドラッグ
        vs.pan(80.0, -40.0, Size::new(800.0, 400.0));
        assert!(approx(vs.center.0, 0.4));
        assert!(approx(vs.center.1, 0.6));

        // dest_rect と組み合わせると、画像がドラッグした分だけ動く
        let view = Size::new(400.0, 300.0);
        let image = Size::new(1000.0, 1000.0);
        let mut vs = ViewState {
            mode: Mode::Fit,
            zoom: 4.0,
            center: (0.5, 0.5),
        };
        let before = vs.dest_rect(view, image, 1.0);
        vs.pan(30.0, 20.0, Size::new(before.width, before.height));
        let after = vs.dest_rect(view, image, 1.0);
        assert!(approx(after.x - before.x, 30.0));
        assert!(approx(after.y - before.y, 20.0));
    }

    #[test]
    fn center_is_clamped_to_image() {
        let mut vs = ViewState::default();
        vs.pan(-10_000.0, 10_000.0, Size::new(100.0, 100.0));
        assert_eq!(vs.center, (1.0, 0.0));
    }

    #[test]
    fn reset_returns_to_fit() {
        let mut vs = ViewState {
            mode: Mode::OneToOne,
            zoom: 5.0,
            center: (0.1, 0.1),
        };
        vs.reset();
        assert_eq!(vs, ViewState::default());
    }

    #[test]
    fn empty_sizes_do_not_panic_or_produce_nan() {
        let mut vs = ViewState::default();
        let r = vs.dest_rect(Size::new(0.0, 0.0), Size::new(100.0, 100.0), 1.0);
        assert_eq!(r.width, 0.0);
        vs.zoom_at(
            2.0,
            Point::new(0.0, 0.0),
            Size::new(0.0, 0.0),
            Size::new(100.0, 100.0),
            1.0,
        );
        vs.pan(10.0, 10.0, Size::new(0.0, 0.0));
        assert_eq!(vs, ViewState::default());
    }
}
