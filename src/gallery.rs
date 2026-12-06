//! 画像の一覧のどこを表示しているか（ページの先頭）と、←→ で送る計算（単位7）。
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pager {
    total: usize,
    start: usize,
    layout: Layout,
}

impl Pager {
    pub fn new(total: usize, layout: Layout) -> Self {
        Self {
            total,
            start: 0,
            layout,
        }
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// 並びを切りかえる。ページの先頭はそのまま
    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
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
}
