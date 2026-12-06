//! 開いている画像ぜんぶの印（★・×）を、番号で扱う入れもの。GTK に依存しない（テストできる）。
//!
//! - 画像の並びは Board と同じ。番号（0 始まり）で印を引く・切りかえる
//! - 保存は marks.rs の `MarksStore`（画像の親フォルダの mikurabe-marks.json）。切りかえるたびにその場で書く
//! - 読めない JSON のフォルダは上書きしない。そのフォルダの画像には印を付けられない（`toggle` が Err）
//! - 書けなかったとき（読み取り専用など）は、印はメモリに残し、`Toggled::save_error` で知らせる
//! - 印の見た目（記号・色・暗くするか）の決め方は `look`

use std::collections::HashSet;
use std::path::PathBuf;

use crate::marks::{ItemInfo, Mark, MarksError, MarksStore, folder_of, now_rfc3339};

/// 切りかえた結果
#[derive(Debug)]
pub struct Toggled {
    /// 切りかえたあとの印（外れたら None）
    pub mark: Option<Mark>,
    /// 保存に失敗したときの理由（印はメモリには付いている）
    pub save_error: Option<MarksError>,
}

pub struct MarkBook {
    paths: Vec<PathBuf>,
    marks: Vec<Option<Mark>>,
    store: MarksStore,
}

impl MarkBook {
    /// `paths` の画像ごとに、既存の JSON から印を戻す。
    /// 読めなかったフォルダは、フォルダごとに1件だけ理由を返す（そのフォルダの画像は印なし）
    pub fn new(paths: Vec<PathBuf>) -> (MarkBook, Vec<String>) {
        let mut store = MarksStore::new();
        let mut errors = Vec::new();
        let mut reported = HashSet::new();
        let marks = paths
            .iter()
            .map(|path| match store.mark_of(path) {
                Ok(mark) => mark,
                Err(e) => {
                    if reported.insert(folder_of(path)) {
                        errors.push(format!("{}: {e}", folder_of(path).display()));
                    }
                    None
                }
            })
            .collect();
        (
            MarkBook {
                paths,
                marks,
                store,
            },
            errors,
        )
    }

    pub fn mark(&self, index: usize) -> Option<Mark> {
        self.marks.get(index).copied().flatten()
    }

    pub fn marks(&self) -> &[Option<Mark>] {
        &self.marks
    }

    /// `index` の画像の印を切りかえて保存する（同じ印なら外す・別の印なら入れかえる）。
    /// `info` は画像から読めたもの（まだなら None。あとで `update_info`）。
    /// Err は JSON が読めないとき（何も変えていない）
    pub fn toggle(
        &mut self,
        index: usize,
        mark: Mark,
        info: Option<ItemInfo>,
    ) -> Result<Toggled, MarksError> {
        let Some(path) = self.paths.get(index) else {
            return Ok(Toggled {
                mark: None,
                save_error: None,
            });
        };
        let now = now_rfc3339();
        let result = self.store.toggle(path, mark, &now, info)?;
        self.marks[index] = result;
        let save_error = self.store.save(path, &now).err();
        Ok(Toggled {
            mark: result,
            save_error,
        })
    }

    /// あとから読めた情報を、印のある画像の記録に入れて保存する。印が無ければ何もしない
    pub fn update_info(&mut self, index: usize, info: ItemInfo) -> Result<(), MarksError> {
        let Some(path) = self.paths.get(index) else {
            return Ok(());
        };
        if self.store.set_info(path, info)? {
            self.store.save(path, &now_rfc3339())?;
        }
        Ok(())
    }
}

/// 印の見た目
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// バッジの文字
    pub glyph: &'static str,
    /// バッジの CSS クラス
    pub class: &'static str,
    /// 絵を暗くするか（× だけ）
    pub dimmed: bool,
}

/// 印がないときは None（バッジなし・暗くしない）
pub fn look(mark: Option<Mark>) -> Option<Look> {
    match mark? {
        Mark::Star => Some(Look {
            glyph: "★",
            class: "mikurabe-badge-star",
            dimmed: false,
        }),
        Mark::Reject => Some(Look {
            glyph: "✕",
            class: "mikurabe-badge-reject",
            dimmed: true,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::FILE_NAME;
    use std::fs;
    use std::path::Path;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let p =
                std::env::temp_dir().join(format!("mikurabe-book-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            TempDir(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
        fn images(&self, names: &[&str]) -> Vec<PathBuf> {
            names.iter().map(|n| self.0.join(n)).collect()
        }
        fn json(&self) -> String {
            fs::read_to_string(self.0.join(FILE_NAME)).unwrap()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn info(seed: u64) -> ItemInfo {
        ItemInfo {
            seed: Some(seed),
            ..Default::default()
        }
    }

    #[test]
    fn keys_toggle_star_and_reject_exclusively() {
        let d = TempDir::new("toggle");
        let (mut book, errors) = MarkBook::new(d.images(&["a.png", "b.png"]));
        assert!(errors.is_empty());
        assert_eq!(book.marks(), [None, None]);

        // s: ★ が付く → もう一度で外れる
        assert_eq!(
            book.toggle(0, Mark::Star, None).unwrap().mark,
            Some(Mark::Star)
        );
        assert_eq!(book.mark(0), Some(Mark::Star));
        assert_eq!(book.toggle(0, Mark::Star, None).unwrap().mark, None);
        assert_eq!(book.mark(0), None);

        // ★ のマスで x → × に変わる（排他）。別のマスには影響しない
        book.toggle(0, Mark::Star, None).unwrap();
        book.toggle(1, Mark::Star, None).unwrap();
        assert_eq!(
            book.toggle(0, Mark::Reject, None).unwrap().mark,
            Some(Mark::Reject)
        );
        assert_eq!(book.marks(), [Some(Mark::Reject), Some(Mark::Star)]);
    }

    #[test]
    fn saves_immediately_and_restores_on_open() {
        let d = TempDir::new("restore");
        let images = d.images(&["a.png", "b.png", "c.png"]);
        let (mut book, _) = MarkBook::new(images.clone());
        book.toggle(1, Mark::Star, None).unwrap();
        book.toggle(2, Mark::Reject, Some(info(42))).unwrap();
        assert!(d.json().contains("\"seed\": 42"), "その場で書かれている");

        let (again, errors) = MarkBook::new(images);
        assert!(errors.is_empty());
        assert_eq!(again.marks(), [None, Some(Mark::Star), Some(Mark::Reject)]);
    }

    #[test]
    fn removing_the_last_mark_deletes_the_file() {
        let d = TempDir::new("delete");
        let (mut book, _) = MarkBook::new(d.images(&["a.png"]));
        book.toggle(0, Mark::Star, None).unwrap();
        assert!(d.path().join(FILE_NAME).exists());
        book.toggle(0, Mark::Star, None).unwrap();
        assert!(!d.path().join(FILE_NAME).exists());
    }

    #[test]
    fn info_read_later_is_written_only_for_marked() {
        let d = TempDir::new("later");
        let (mut book, _) = MarkBook::new(d.images(&["a.png", "b.png"]));
        // 印の前に読み終わっても、印が無ければ何も書かない
        book.update_info(1, info(9)).unwrap();
        assert!(!d.path().join(FILE_NAME).exists());

        book.toggle(0, Mark::Star, None).unwrap();
        assert!(d.json().contains("\"seed\": null"));
        book.update_info(0, info(7)).unwrap();
        assert!(d.json().contains("\"seed\": 7"));
    }

    #[test]
    fn broken_json_is_reported_once_and_never_overwritten() {
        let d = TempDir::new("broken");
        fs::write(d.path().join(FILE_NAME), "{ broken").unwrap();
        let (mut book, errors) = MarkBook::new(d.images(&["a.png", "b.png"]));
        assert_eq!(errors.len(), 1, "フォルダごとに1件");
        assert!(book.toggle(0, Mark::Star, None).is_err());
        assert_eq!(book.mark(0), None, "印は付けない");
        assert!(book.update_info(0, info(1)).is_err());
        assert_eq!(d.json(), "{ broken");
    }

    #[test]
    fn save_failure_keeps_mark_in_memory() {
        // フォルダが無い → 書けない。印はメモリに残り、理由が返る
        let d = TempDir::new("nowrite");
        let missing = d.path().join("gone");
        let (mut book, _) = MarkBook::new(vec![missing.join("a.png")]);
        let toggled = book.toggle(0, Mark::Star, None).unwrap();
        assert_eq!(toggled.mark, Some(Mark::Star));
        assert!(toggled.save_error.is_some());
        assert_eq!(book.mark(0), Some(Mark::Star));
    }

    #[test]
    fn look_of_each_mark() {
        assert_eq!(look(None), None);
        let star = look(Some(Mark::Star)).unwrap();
        assert_eq!(star.glyph, "★");
        assert!(!star.dimmed);
        let reject = look(Some(Mark::Reject)).unwrap();
        assert_eq!(reject.glyph, "✕");
        assert!(reject.dimmed, "× のマスは暗い");
        assert_ne!(star.class, reject.class);
    }
}
