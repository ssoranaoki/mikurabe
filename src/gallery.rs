//! 画像の一覧のどこを表示しているか（ページの先頭）と、←→ で送る計算（単位7）。
//! サムネイルの帯の計算（範囲→枠の形、クリック→ページの先頭、帯のスクロール量。単位8）もここに置く。
//! 1枚表示に入る・出るときの戻り先の計算（単位10）もここに置く。
//! GTK には依存しない。

use std::ops::Range;

use crate::layout::Layout;

/// 全 `total` 枚のうち、`start` 番目（0 始まり）から今の並びのマスの数だけを表示する。
///
/// - ←→ は「今のマスの数」ずつ送る。端（最初・最後のページ）では止まる（回らない）
/// - 並びを切りかえても `start` はそのまま。先頭の画像は同じマスに残り、ページの境目は
///   「マスの数の倍数」にそろえない（案）。そのため 2×2 で送ったあと 3×3 にすると、
///   ページの境目が倍数からずれることがある
/// - 最後のページで足りないマスは空き（`range` が `cells` より短くなる）
/// - 1枚表示（`Layout::Single`）の間は `saved` に入る前の並びと先頭を覚えておく
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pager {
    total: usize,
    start: usize,
    layout: Layout,
    /// 1枚表示に入る前の（並び, ページの先頭）。1枚表示の間だけ Some
    saved: Option<(Layout, usize)>,
}

impl Pager {
    pub fn new(total: usize, layout: Layout) -> Self {
        Self {
            total,
            start: 0,
            layout,
            saved: None,
        }
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// 並びを切りかえる。ページの先頭はそのまま。
    /// 1枚表示の間に呼ぶと、1枚表示を抜けてその並びにする（今の画像がページに入るようにする）。
    /// `Single` を渡したら、いまの先頭の画像で1枚表示に入る
    pub fn set_layout(&mut self, layout: Layout) {
        if layout == Layout::Single {
            self.enter_single(self.start);
        } else if let Some((_, saved_start)) = self.saved.take() {
            self.start = self.start_showing(layout, saved_start, self.start);
            self.layout = layout;
        } else {
            self.layout = layout;
        }
    }

    pub fn is_single(&self) -> bool {
        self.saved.is_some()
    }

    /// `layout` の並びで `current` 番目の画像がページに入る先頭。
    /// `preferred` のページに入っていればそれ、無ければ `current` を先頭にする
    /// （最後のほうは空きマスが出ないよう、全部 − マスの数で止める。jump_to と同じ考え方）
    fn start_showing(&self, layout: Layout, preferred: usize, current: usize) -> usize {
        let cells = layout.cells();
        if (preferred..preferred + cells).contains(&current) {
            preferred
        } else {
            current.min(self.total.saturating_sub(cells))
        }
    }

    /// `index` 番目の画像だけの1枚表示に入る。入る前の並びとページの先頭を覚える。
    /// 入れたら true。すでに1枚表示中・範囲の外の番号は何もしない（false）
    pub fn enter_single(&mut self, index: usize) -> bool {
        if self.is_single() || index >= self.total {
            return false;
        }
        self.saved = Some((self.layout, self.start));
        self.layout = Layout::Single;
        self.start = index;
        true
    }

    /// 1枚表示を出て、入る前の並びに戻る。出られたら true、1枚表示でなければ false。
    /// 先頭は入る前のまま。ただし1枚表示の間に送って、今の画像が入る前のページから外れたら、
    /// 今の画像を含むページにする（案: 見ていた画像を見失わない）
    pub fn exit_single(&mut self) -> bool {
        let Some((layout, saved_start)) = self.saved.take() else {
            return false;
        };
        self.start = self.start_showing(layout, saved_start, self.start);
        self.layout = layout;
        true
    }

    /// 今表示している画像の番号（0 始まり）。空きマスは含まない
    pub fn range(&self) -> Range<usize> {
        self.start..self.total.min(self.start + self.layout.cells())
    }

    pub fn can_prev(&self) -> bool {
        self.start > 0
    }

    pub fn can_next(&self) -> bool {
        self.start + self.layout.cells() < self.total
    }

    /// 次のページへ。送れたら true、最後のページなら何もせず false
    pub fn next(&mut self) -> bool {
        if !self.can_next() {
            return false;
        }
        self.start += self.layout.cells();
        true
    }

    /// 前のページへ。送れたら true、最初のページなら何もせず false。
    /// 先頭が中途半端な位置（並びを切りかえたあと）でも、0 より前には行かない
    pub fn prev(&mut self) -> bool {
        if !self.can_prev() {
            return false;
        }
        self.start = self.start.saturating_sub(self.layout.cells());
        true
    }

    /// 帯の `index` 番目（0 始まり）を押したときのページの先頭の決め方（案）。
    /// - 今のページに入っている画像なら何もしない（false）。すでに見えているので、ページを動かさない
    /// - 外の画像なら、その画像を先頭にする。ただし最後のほうで空きマスが出ないよう、
    ///   最後のページの先頭（全部 − マスの数）で止める。押した画像はどちらでもページに入る
    ///
    /// 動かしたら true。範囲の外の番号は何もしない（false）
    pub fn jump_to(&mut self, index: usize) -> bool {
        if index >= self.total || self.range().contains(&index) {
            return false;
        }
        self.start = index.min(self.total.saturating_sub(self.layout.cells()));
        true
    }

    /// 副題の文字。いつも「範囲 / 全部の枚数」の形（案）。
    /// 例: 「10–18 / 24」、1枚だけなら「24 / 24」、全部が1ページなら「1–4 / 4」。0枚なら空
    pub fn subtitle(&self) -> String {
        let range = self.range();
        if range.is_empty() {
            return String::new();
        }
        let (first, last) = (range.start + 1, range.end);
        if first == last {
            format!("{last} / {}", self.total)
        } else {
            format!("{first}–{last} / {}", self.total)
        }
    }
}

/// 帯の1項目が、表示中の範囲を囲む枠のどの部分か。
/// 範囲に入る項目をつなげて、1つの角丸の枠に見せる（左端だけ・右端だけ角丸、間は線なし）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePart {
    Outside,
    /// 範囲が1枚だけ（左右とも角丸）
    Only,
    First,
    Middle,
    Last,
}

pub fn frame_part(range: &Range<usize>, index: usize) -> FramePart {
    if !range.contains(&index) {
        return FramePart::Outside;
    }
    match (index == range.start, index + 1 == range.end) {
        (true, true) => FramePart::Only,
        (true, false) => FramePart::First,
        (false, true) => FramePart::Last,
        (false, false) => FramePart::Middle,
    }
}

/// 帯をどこまでスクロールすれば `range` が見えるか。
/// `current` は今のスクロール位置、`page` は見えている幅、`pitch` は項目1つの幅（どれも同じ単位）。
/// すでに全部見えていれば動かさない。入りきらないときは範囲の左端（先頭）を優先して見せる
pub fn scroll_offset(current: f64, page: f64, pitch: f64, range: &Range<usize>) -> f64 {
    let left = range.start as f64 * pitch;
    let right = range.end as f64 * pitch;
    if left < current {
        left
    } else if right > current + page {
        (right - page).min(left).max(0.0)
    } else {
        current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_and_prev_move_by_cell_count() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        assert_eq!(p.range(), 0..9);
        assert!(p.next());
        assert_eq!(p.range(), 9..18);
        assert!(p.next());
        // 最後のページは 6 枚（残り3マスは空き）
        assert_eq!(p.range(), 18..24);
        assert!(p.prev());
        assert_eq!(p.range(), 9..18);
        assert!(p.prev());
        assert_eq!(p.range(), 0..9);
    }

    #[test]
    fn stops_at_both_ends() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        assert!(!p.can_prev());
        assert!(!p.prev());
        assert_eq!(p.range(), 0..9);
        p.next();
        p.next();
        assert!(!p.can_next());
        assert!(!p.next());
        assert_eq!(p.range(), 18..24);
        assert!(p.can_prev());
    }

    #[test]
    fn exact_multiple_has_no_empty_last_page() {
        let mut p = Pager::new(18, Layout::ThreeByThree);
        assert!(p.next());
        assert_eq!(p.range(), 9..18);
        assert!(!p.can_next());
    }

    #[test]
    fn fewer_images_than_cells_cannot_move() {
        for total in [0, 1, 4] {
            let p = Pager::new(total, Layout::ThreeByThree);
            assert!(!p.can_prev());
            assert!(!p.can_next());
            assert_eq!(p.range(), 0..total);
        }
        // ちょうどマスの数と同じ枚数でも送れない
        assert!(!Pager::new(4, Layout::TwoByTwo).can_next());
    }

    #[test]
    fn layout_change_keeps_first_image() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        p.next();
        assert_eq!(p.range(), 9..18);
        p.set_layout(Layout::TwoByTwo);
        assert_eq!(p.layout(), Layout::TwoByTwo);
        assert_eq!(p.range(), 9..13);
        assert_eq!(p.subtitle(), "10–13 / 24");
        // ページの境目は先頭から数える（倍数にそろえない）
        assert!(p.next());
        assert_eq!(p.range(), 13..17);
    }

    #[test]
    fn prev_from_unaligned_start_stops_at_zero() {
        let mut p = Pager::new(24, Layout::TwoByTwo);
        p.next(); // 4..8
        p.set_layout(Layout::ThreeByThree);
        assert_eq!(p.range(), 4..13);
        assert!(p.prev());
        assert_eq!(p.range(), 0..9);
        assert!(!p.can_prev());
    }

    #[test]
    fn layout_change_near_end_still_shows_last_image() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        p.next();
        p.next(); // 18..24
        p.set_layout(Layout::OneByTwo);
        assert_eq!(p.range(), 18..20);
        assert!(p.can_next());
        p.set_layout(Layout::ThreeByThree);
        assert_eq!(p.range(), 18..24);
    }

    #[test]
    fn subtitle_is_range_over_total() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        assert_eq!(p.subtitle(), "1–9 / 24");
        p.next();
        assert_eq!(p.subtitle(), "10–18 / 24");
        p.next();
        assert_eq!(p.subtitle(), "19–24 / 24");
        // 最後のページが1枚だけなら範囲にしない
        let mut p = Pager::new(10, Layout::ThreeByThree);
        p.next();
        assert_eq!(p.subtitle(), "10 / 10");
        // 全部が1ページ
        assert_eq!(Pager::new(4, Layout::TwoByTwo).subtitle(), "1–4 / 4");
        assert_eq!(Pager::new(1, Layout::OneByTwo).subtitle(), "1 / 1");
        assert_eq!(Pager::new(0, Layout::OneByTwo).subtitle(), "");
    }

    #[test]
    fn single_shows_one_image_and_moves_one_by_one() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        assert!(p.enter_single(4));
        assert!(p.is_single());
        assert_eq!(p.layout(), Layout::Single);
        assert_eq!(p.range(), 4..5);
        assert_eq!(p.subtitle(), "5 / 24");
        assert!(p.next());
        assert_eq!(p.range(), 5..6);
        assert!(p.prev());
        assert!(p.prev());
        assert_eq!(p.range(), 3..4);
        // 端で止まる
        let mut p = Pager::new(3, Layout::OneByThree);
        assert!(p.enter_single(0));
        assert!(!p.can_prev());
        assert!(!p.prev());
        assert!(p.next());
        assert!(p.next());
        assert!(!p.can_next());
        assert!(!p.next());
        assert_eq!(p.range(), 2..3);
    }

    #[test]
    fn enter_single_rejects_bad_index_and_double_entry() {
        let mut p = Pager::new(5, Layout::ThreeByThree);
        assert!(!p.enter_single(5));
        assert!(!p.is_single());
        assert!(p.enter_single(1));
        assert!(!p.enter_single(2));
        assert_eq!(p.range(), 1..2);
        assert!(!Pager::new(5, Layout::TwoByTwo).exit_single());
    }

    #[test]
    fn exit_single_restores_layout_and_page() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        p.next(); // 9..18
        assert!(p.enter_single(12));
        assert!(p.exit_single());
        assert!(!p.is_single());
        assert_eq!(p.layout(), Layout::ThreeByThree);
        assert_eq!(p.range(), 9..18);
        // 1枚表示の間に、入る前のページの中で送っても、ページはそのまま
        assert!(p.enter_single(12));
        assert!(p.next());
        assert!(p.exit_single());
        assert_eq!(p.range(), 9..18);
    }

    #[test]
    fn exit_single_follows_current_image_out_of_old_page() {
        let mut p = Pager::new(24, Layout::TwoByTwo);
        assert!(p.enter_single(3)); // 元のページは 0..4
        for _ in 0..3 {
            p.next();
        }
        assert_eq!(p.range(), 6..7);
        assert!(p.exit_single());
        assert_eq!(p.layout(), Layout::TwoByTwo);
        assert_eq!(p.range(), 6..10);
        // 最後のほうは空きマスを作らない
        let mut p = Pager::new(24, Layout::ThreeByThree);
        p.enter_single(0);
        for _ in 0..22 {
            p.next();
        }
        assert!(p.exit_single());
        assert_eq!(p.range(), 15..24);
        assert!(p.range().contains(&22));
    }

    #[test]
    fn choosing_a_layout_leaves_single() {
        let mut p = Pager::new(24, Layout::TwoByTwo);
        p.enter_single(2); // 元のページ 0..4
        p.set_layout(Layout::ThreeByThree);
        assert!(!p.is_single());
        assert_eq!(p.layout(), Layout::ThreeByThree);
        // 元の先頭 0 の 3×3（0..9）に 2 が入るので、そこへ
        assert_eq!(p.range(), 0..9);
        // 送ったあとで選ぶと、今の画像が先頭
        let mut p = Pager::new(24, Layout::TwoByTwo);
        p.enter_single(2);
        for _ in 0..10 {
            p.next();
        }
        p.set_layout(Layout::OneByThree);
        assert_eq!(p.range(), 12..15);
        // 並び直しのあとは、1枚表示を抜けた状態で戻り先は残らない
        assert!(!p.exit_single());
    }

    #[test]
    fn jump_to_in_single_keeps_single() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        p.enter_single(0);
        assert!(!p.jump_to(0));
        assert!(p.jump_to(10));
        assert!(p.is_single());
        assert_eq!(p.range(), 10..11);
        assert!(p.jump_to(23));
        assert_eq!(p.range(), 23..24);
    }

    #[test]
    fn frame_parts_join_into_one_frame() {
        let r = 3..6;
        assert_eq!(frame_part(&r, 2), FramePart::Outside);
        assert_eq!(frame_part(&r, 3), FramePart::First);
        assert_eq!(frame_part(&r, 4), FramePart::Middle);
        assert_eq!(frame_part(&r, 5), FramePart::Last);
        assert_eq!(frame_part(&r, 6), FramePart::Outside);
        assert_eq!(frame_part(&(7..8), 7), FramePart::Only);
        assert_eq!(frame_part(&(0..0), 0), FramePart::Outside);
    }

    #[test]
    fn jump_to_keeps_page_when_image_is_visible() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        assert!(!p.jump_to(5));
        assert_eq!(p.range(), 0..9);
        assert!(!p.jump_to(24));
        assert_eq!(p.range(), 0..9);
    }

    #[test]
    fn jump_to_puts_clicked_image_first() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        assert!(p.jump_to(10));
        assert_eq!(p.range(), 10..19);
        assert_eq!(p.subtitle(), "11–19 / 24");
        // 先頭が倍数でなくても、その先は先頭から数えて送る
        assert!(p.next());
        assert_eq!(p.range(), 19..24);
        // 前へも 0 より前には行かない
        assert!(p.jump_to(0));
        assert_eq!(p.range(), 0..9);
    }

    #[test]
    fn jump_to_near_end_fills_last_page() {
        let mut p = Pager::new(24, Layout::ThreeByThree);
        assert!(p.jump_to(22));
        assert_eq!(p.range(), 15..24);
        assert!(p.range().contains(&22));
        assert!(!p.can_next());
        // 全部がマスに入る枚数なら先頭は 0 のまま
        let mut small = Pager::new(5, Layout::OneByTwo);
        assert!(small.jump_to(4));
        assert_eq!(small.range(), 3..5);
        let mut fewer = Pager::new(4, Layout::ThreeByThree);
        assert!(!fewer.jump_to(3));
    }

    #[test]
    fn scroll_offset_shows_range() {
        // 項目幅 100、見える幅 500（5項目）
        // すでに見えている → 動かさない
        assert_eq!(scroll_offset(0.0, 500.0, 100.0, &(0..3)), 0.0);
        // 右に外れている → 範囲の右端が見えるところまで
        assert_eq!(scroll_offset(0.0, 500.0, 100.0, &(6..9)), 400.0);
        // 左に外れている → 範囲の左端に合わせる
        assert_eq!(scroll_offset(900.0, 500.0, 100.0, &(2..5)), 200.0);
        // 入りきらない範囲は先頭を優先
        assert_eq!(scroll_offset(0.0, 500.0, 100.0, &(10..19)), 1000.0);
        // 負にならない
        assert_eq!(scroll_offset(0.0, 500.0, 100.0, &(0..0)), 0.0);
    }
}
