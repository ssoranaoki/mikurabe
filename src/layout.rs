//! グリッドの並び（1×2・1×3・2×2・3×3、と1枚表示）と、マスの数・位置の計算（単位6・単位10）。GTK には依存しない。

/// 並べ方の選択肢。1×N は横に N 個並べる
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    OneByTwo,
    OneByThree,
    TwoByTwo,
    ThreeByThree,
    /// 1枚だけを窓いっぱいに出す（単位10）。DropDown には出さない（`ALL` に入れない）。
    /// マスが1つの並びとして扱うので、送る・帯の枠・副題は他の並びと同じ計算で動く
    Single,
}

impl Layout {
    /// DropDown の並びと同じ順（1枚表示は含まない）
    pub const ALL: [Layout; 4] = [
        Layout::OneByTwo,
        Layout::OneByThree,
        Layout::TwoByTwo,
        Layout::ThreeByThree,
    ];

    /// 渡した枚数から決める既定の並び。1〜2枚→1×2、3枚→1×3、4枚→2×2、5枚以上→3×3
    /// （0枚は何も並ばないので 1×2）
    pub fn default_for_count(count: usize) -> Self {
        match count {
            0..=2 => Layout::OneByTwo,
            3 => Layout::OneByThree,
            4 => Layout::TwoByTwo,
            _ => Layout::ThreeByThree,
        }
    }

    pub fn rows(self) -> usize {
        match self {
            Layout::Single | Layout::OneByTwo | Layout::OneByThree => 1,
            Layout::TwoByTwo => 2,
            Layout::ThreeByThree => 3,
        }
    }

    pub fn columns(self) -> usize {
        match self {
            Layout::Single => 1,
            Layout::OneByTwo | Layout::TwoByTwo => 2,
            Layout::OneByThree | Layout::ThreeByThree => 3,
        }
    }

    /// マスの数
    pub fn cells(self) -> usize {
        self.rows() * self.columns()
    }

    /// DropDown に出す名前
    pub fn label(self) -> &'static str {
        match self {
            Layout::OneByTwo => "1×2",
            Layout::OneByThree => "1×3",
            Layout::TwoByTwo => "2×2",
            Layout::ThreeByThree => "3×3",
            Layout::Single => "1枚",
        }
    }

    /// DropDown の位置（`ALL` の添字）。DropDown に無い並び（1枚表示）は None
    pub fn index(self) -> Option<u32> {
        Layout::ALL
            .iter()
            .position(|l| *l == self)
            .map(|i| i as u32)
    }

    /// DropDown の位置から。範囲外は None
    pub fn from_index(index: u32) -> Option<Self> {
        Layout::ALL.get(index as usize).copied()
    }

    /// マス番号（左上から右へ、次の行へ）の (行, 列)
    pub fn position(self, cell: usize) -> (usize, usize) {
        (cell / self.columns(), cell % self.columns())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_follows_image_count() {
        assert_eq!(Layout::default_for_count(0), Layout::OneByTwo);
        assert_eq!(Layout::default_for_count(1), Layout::OneByTwo);
        assert_eq!(Layout::default_for_count(2), Layout::OneByTwo);
        assert_eq!(Layout::default_for_count(3), Layout::OneByThree);
        assert_eq!(Layout::default_for_count(4), Layout::TwoByTwo);
        assert_eq!(Layout::default_for_count(5), Layout::ThreeByThree);
        assert_eq!(Layout::default_for_count(100), Layout::ThreeByThree);
    }

    #[test]
    fn rows_and_columns() {
        let table = [
            (Layout::OneByTwo, 1, 2),
            (Layout::OneByThree, 1, 3),
            (Layout::TwoByTwo, 2, 2),
            (Layout::ThreeByThree, 3, 3),
        ];
        for (layout, rows, columns) in table {
            assert_eq!(layout.rows(), rows);
            assert_eq!(layout.columns(), columns);
            assert_eq!(layout.cells(), rows * columns);
        }
    }

    #[test]
    fn single_is_one_cell_and_not_in_the_drop_down() {
        assert_eq!(Layout::Single.cells(), 1);
        assert_eq!(Layout::Single.position(0), (0, 0));
        assert!(!Layout::ALL.contains(&Layout::Single));
    }

    #[test]
    fn position_runs_left_to_right_then_down() {
        assert_eq!(Layout::OneByThree.position(2), (0, 2));
        assert_eq!(Layout::TwoByTwo.position(2), (1, 0));
        assert_eq!(Layout::ThreeByThree.position(8), (2, 2));
    }

    #[test]
    fn index_round_trips_and_rejects_out_of_range() {
        for layout in Layout::ALL {
            assert_eq!(layout.index().and_then(Layout::from_index), Some(layout));
        }
        assert_eq!(Layout::Single.index(), None);
        assert_eq!(Layout::from_index(4), None);
        assert_eq!(Layout::from_index(u32::MAX), None);
    }
}
