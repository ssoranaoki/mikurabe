//! 情報欄に出す文字の組み立て。GTK に依存しない（テストできる）。

use crate::marks::Mark;

/// 読めなかった項目の表示
pub const MISSING: &str = "—";

/// ファイルサイズ。GNOME（glib の format_size）と同じ 1000 区切り: 「980 バイト」「12.3 kB」「1.5 MB」
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["kB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} バイト");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 999.95 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// 印の行の表示。印がなければ None（呼ぶ側が「—」を出す）
pub fn mark_text(mark: Option<Mark>) -> Option<&'static str> {
    mark.map(|mark| match mark {
        Mark::Star => "★",
        Mark::Reject => "×",
    })
}

/// 寸法「1024 × 1024」
pub fn format_dimensions(width: i32, height: i32) -> String {
    format!("{width} × {height}")
}

/// 見つかった値（代表が先頭）を1つの文字にする。
/// 1件ならそのまま。2件以上なら代表のあとに「他 N 件」と、ほかの値を全部並べる。0件なら None
pub fn with_others(items: &[String]) -> Option<String> {
    let (first, rest) = items.split_first()?;
    if rest.is_empty() {
        return Some(first.clone());
    }
    Some(format!(
        "{first}\n\n他 {} 件:\n{}",
        rest.len(),
        rest.join("\n")
    ))
}

/// シードの並び（代表が先頭）を `with_others` の形にする
pub fn seeds_text(seeds: &[u64]) -> Option<String> {
    let items: Vec<String> = seeds.iter().map(u64::to_string).collect();
    with_others(&items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_rows() {
        assert_eq!(mark_text(Some(Mark::Star)), Some("★"));
        assert_eq!(mark_text(Some(Mark::Reject)), Some("×"));
        assert_eq!(mark_text(None), None);
    }

    #[test]
    fn size_units() {
        assert_eq!(format_size(0), "0 バイト");
        assert_eq!(format_size(999), "999 バイト");
        assert_eq!(format_size(1000), "1.0 kB");
        assert_eq!(format_size(12_345), "12.3 kB");
        assert_eq!(format_size(1_500_000), "1.5 MB");
        assert_eq!(format_size(1_534_000), "1.5 MB");
        // 丸めると 1000.0 kB になる境目は MB へ繰り上げる
        assert_eq!(format_size(999_999), "1.0 MB");
        assert_eq!(format_size(2_300_000_000), "2.3 GB");
    }

    #[test]
    fn dimensions() {
        assert_eq!(format_dimensions(1024, 768), "1024 × 768");
    }

    #[test]
    fn others() {
        assert_eq!(with_others(&[]), None);
        assert_eq!(with_others(&["a".into()]), Some("a".to_string()));
        assert_eq!(
            with_others(&["a".into(), "b".into(), "c".into()]),
            Some("a\n\n他 2 件:\nb\nc".to_string())
        );
    }

    #[test]
    fn seeds() {
        assert_eq!(seeds_text(&[]), None);
        assert_eq!(seeds_text(&[1001]), Some("1001".to_string()));
        assert_eq!(seeds_text(&[1, 2]), Some("1\n\n他 1 件:\n2".to_string()));
    }
}
