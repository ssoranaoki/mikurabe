//! ★ の付いた画像を、画像の親フォルダの `starred/` へ移す。GTK に依存しない。規則は docs/v0.2.md「4. ★ を starred/ へ移す」。
//!
//! - `plan`: どれをどこへ移すか（同じ名前が移し先にあるものは、移さない側に分ける）
//! - `execute`: 計画どおりに移す。上書き・改名・コピー＋削除はしない（別のファイルシステムなら失敗として返す）
//! - 移した画像の印と情報は、元のフォルダの JSON から `starred/mikurabe-marks.json` へ引っ越す
//! - 複数のフォルダを混ぜて開いたときは、画像ごとに自分の親フォルダの `starred/` へ

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Map;

use crate::marks::{ItemInfo, Mark, MarkEntry, MarksError, MarksFile, file_key, folder_of};

/// 移し先のフォルダ名
pub const DIR_NAME: &str = "starred";

/// 1枚分の移動
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
}

/// 移す計画
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub moves: Vec<Move>,
    /// 移し先に同じ名前があって、移さない画像の名前
    pub conflicts: Vec<String>,
}

impl Plan {
    /// 移し先のフォルダ（重ならない・出てきた順）
    pub fn destinations(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        for m in &self.moves {
            // （if let の && つなぎは Rust 1.88 から。rust-version 1.85 に合わせて分ける）
            let Some(dir) = m.to.parent() else {
                continue;
            };
            if !dirs.iter().any(|d| d == dir) {
                dirs.push(dir.to_path_buf());
            }
        }
        dirs
    }
}

/// ★ の枚数
pub fn star_count(marks: &[Option<Mark>]) -> usize {
    marks.iter().filter(|m| **m == Some(Mark::Star)).count()
}

/// `images`（開いている画像）のうち ★ のものを、それぞれの親フォルダの `starred/` へ移す計画にする。
/// `marks` は `images` と同じ並び。ファイルシステムは見るだけで、何も変えない
pub fn plan(images: &[PathBuf], marks: &[Option<Mark>]) -> Plan {
    let mut plan = Plan::default();
    for (image, mark) in images.iter().zip(marks) {
        if *mark != Some(Mark::Star) {
            continue;
        }
        let Some(name) = image.file_name() else {
            continue;
        };
        let to = folder_of(image).join(DIR_NAME).join(name);
        if exists(&to) {
            plan.conflicts.push(name.to_string_lossy().into_owned());
        } else {
            plan.moves.push(Move {
                from: image.clone(),
                to,
            });
        }
    }
    plan
}

/// 移した結果
#[derive(Debug, Default)]
pub struct Outcome {
    /// 移せた画像（移す前のパス）
    pub moved: Vec<PathBuf>,
    /// 同じ名前があって移さなかった画像の名前
    pub conflicts: Vec<String>,
    /// 移そうとして失敗した画像（名前, 理由）
    pub failed: Vec<(String, String)>,
    /// 印の JSON の引っ越しに失敗したもの（理由の文）
    pub marks_errors: Vec<String>,
}

/// 計画どおりに移す。`now` は JSON の `updated_at`。
/// 移す直前にも、移し先に同じ名前がないか確かめる（`rename` は上書きするため）
pub fn execute(plan: &Plan, now: &str) -> Outcome {
    let mut outcome = Outcome {
        conflicts: plan.conflicts.clone(),
        ..Outcome::default()
    };
    for m in &plan.moves {
        let name = m
            .from
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if exists(&m.to) {
            outcome.conflicts.push(name);
            continue;
        }
        let result = match m.to.parent() {
            Some(dir) => fs::create_dir_all(dir).and_then(|()| fs::rename(&m.from, &m.to)),
            None => Err(std::io::Error::other("移し先がありません")),
        };
        match result {
            Ok(()) => outcome.moved.push(m.from.clone()),
            Err(e) => outcome.failed.push((name, e.to_string())),
        }
    }

    // 印と情報の引っ越し。元のフォルダごとに1回
    let mut by_folder: Vec<(PathBuf, Vec<String>)> = Vec::new();
    for from in &outcome.moved {
        let (Some(name), folder) = (file_key(from), folder_of(from)) else {
            continue;
        };
        match by_folder.iter_mut().find(|(f, _)| *f == folder) {
            Some((_, names)) => names.push(name),
            None => by_folder.push((folder, vec![name])),
        }
    }
    for (folder, names) in by_folder {
        if let Err(e) = migrate_marks(&folder, &names, now) {
            outcome
                .marks_errors
                .push(format!("{}: {e}", folder.display()));
        }
    }
    outcome
}

/// `folder` の JSON から `names` の項目を取り出して、`folder/starred/` の JSON へ ★ で足す。
/// どちらかの JSON が読めないときは、何も書かずに Err（壊れた JSON は上書きしない）。
/// 先に移し先を書き、そのあと元を書く（途中で止まっても、印が両方から消えることはない）
fn migrate_marks(folder: &Path, names: &[String], now: &str) -> Result<(), MarksError> {
    let mut src = MarksFile::load(folder)?;
    let mut dst = MarksFile::load(&folder.join(DIR_NAME))?;
    let taken: Vec<MarkEntry> = src
        .entries()
        .iter()
        .filter(|e| names.contains(&e.file))
        .cloned()
        .collect();
    for name in names {
        src.remove(name);
        // 元の JSON に項目がなければ（保存に失敗していたときなど）印だけ作る
        let mut entry = taken
            .iter()
            .find(|e| &e.file == name)
            .cloned()
            .unwrap_or_else(|| MarkEntry {
                file: name.clone(),
                mark: Mark::Star,
                marked_at: None,
                info: ItemInfo::default(),
                extra: Map::new(),
            });
        entry.mark = Mark::Star;
        dst.insert(entry);
    }
    dst.save(now)?;
    src.save(now)
}

/// 結果を、画面に出す短い文にする。移せたものと、そうでないものは別の文にする
pub fn summarize(outcome: &Outcome) -> Vec<String> {
    let mut lines = Vec::new();
    if !outcome.moved.is_empty() {
        lines.push(format!(
            "{} 枚を {DIR_NAME}/ へ移しました",
            outcome.moved.len()
        ));
    }
    if !outcome.conflicts.is_empty() {
        lines.push(format!(
            "移せませんでした（{DIR_NAME}/ に同じ名前があります）: {}",
            names(&outcome.conflicts)
        ));
    }
    if !outcome.failed.is_empty() {
        let failed: Vec<String> = outcome.failed.iter().map(|(n, _)| n.clone()).collect();
        lines.push(format!(
            "移せませんでした: {}（{}）",
            names(&failed),
            outcome.failed[0].1
        ));
    }
    for error in &outcome.marks_errors {
        lines.push(format!("印の記録を移せませんでした: {error}"));
    }
    lines
}

/// 名前を3つまで並べ、残りは「ほか N 枚」
fn names(names: &[String]) -> String {
    const SHOWN: usize = 3;
    let mut text = names
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join("、");
    if names.len() > SHOWN {
        text.push_str(&format!(" ほか {} 枚", names.len() - SHOWN));
    }
    text
}

/// 何かある（シンボリックリンクの先が無くても、リンク自体があれば「ある」）
fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::FILE_NAME;

    const NOW: &str = "2026-12-06T10:00:00Z";

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir()
                .join(format!("mikurabe-starred-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            // folder_of は canonicalize するので、比べやすいよう先に正しい形にする
            TempDir(fs::canonicalize(p).unwrap())
        }
        fn path(&self) -> &Path {
            &self.0
        }
        /// 中身を書いた画像ファイルを作ってパスを返す
        fn image(&self, name: &str) -> PathBuf {
            let p = self.0.join(name);
            fs::write(&p, name).unwrap();
            p
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// 印の JSON を書く（info.seed つき）
    fn write_marks(folder: &Path, items: &[(&str, Mark, u64)]) {
        let mut f = MarksFile::empty(folder);
        for (name, mark, seed) in items {
            f.toggle(
                name,
                *mark,
                NOW,
                Some(ItemInfo {
                    seed: Some(*seed),
                    ..Default::default()
                }),
            );
        }
        f.save(NOW).unwrap();
    }

    #[test]
    fn moves_only_starred_and_carries_marks() {
        let d = TempDir::new("move");
        let images = vec![d.image("a.png"), d.image("b.png"), d.image("c.png")];
        let marks = [Some(Mark::Star), Some(Mark::Reject), Some(Mark::Star)];
        write_marks(
            d.path(),
            &[
                ("a.png", Mark::Star, 1),
                ("b.png", Mark::Reject, 2),
                ("c.png", Mark::Star, 3),
            ],
        );

        let plan = plan(&images, &marks);
        assert_eq!(plan.moves.len(), 2);
        assert!(plan.conflicts.is_empty());
        assert_eq!(plan.destinations(), vec![d.path().join("starred")]);
        let outcome = execute(&plan, NOW);

        assert_eq!(outcome.moved, vec![images[0].clone(), images[2].clone()]);
        assert!(outcome.failed.is_empty() && outcome.marks_errors.is_empty());
        // 画像: ★ だけ移り、× は元に残る。中身はそのまま
        assert!(!images[0].exists() && !images[2].exists());
        assert!(images[1].exists());
        assert_eq!(
            fs::read_to_string(d.path().join("starred/a.png")).unwrap(),
            "a.png"
        );
        // 元の JSON は残った印（b の × だけ）、starred/ の JSON は ★ の2枚（シードごと）
        let src = MarksFile::load(d.path()).unwrap();
        assert_eq!(src.entries().len(), 1);
        assert_eq!(src.mark_of("b.png"), Some(Mark::Reject));
        let dst = MarksFile::load(&d.path().join("starred")).unwrap();
        assert_eq!(dst.entries().len(), 2);
        assert_eq!(dst.get("a.png").unwrap().info.seed, Some(1));
        assert_eq!(dst.get("c.png").unwrap().mark, Mark::Star);
        assert_eq!(dst.get("c.png").unwrap().info.seed, Some(3));
        assert_eq!(
            summarize(&outcome),
            vec!["2 枚を starred/ へ移しました".to_string()]
        );
    }

    #[test]
    fn source_json_disappears_when_nothing_is_left() {
        let d = TempDir::new("lastone");
        let images = vec![d.image("a.png")];
        write_marks(d.path(), &[("a.png", Mark::Star, 1)]);
        let outcome = execute(&plan(&images, &[Some(Mark::Star)]), NOW);
        assert_eq!(outcome.moved.len(), 1);
        assert!(
            !d.path().join(FILE_NAME).exists(),
            "残った印が 0 なら消える"
        );
        assert!(d.path().join("starred").join(FILE_NAME).exists());
    }

    #[test]
    fn same_name_in_destination_is_never_overwritten() {
        let d = TempDir::new("conflict");
        let images = vec![d.image("a.png"), d.image("b.png")];
        fs::create_dir(d.path().join("starred")).unwrap();
        fs::write(d.path().join("starred/a.png"), "OLD").unwrap();
        write_marks(
            d.path(),
            &[("a.png", Mark::Star, 1), ("b.png", Mark::Star, 2)],
        );

        let plan = plan(&images, &[Some(Mark::Star), Some(Mark::Star)]);
        assert_eq!(plan.conflicts, vec!["a.png".to_string()]);
        assert_eq!(plan.moves.len(), 1);
        let outcome = execute(&plan, NOW);

        assert_eq!(outcome.moved, vec![images[1].clone()]);
        assert_eq!(outcome.conflicts, vec!["a.png".to_string()]);
        // 移し先の a.png は元のまま。元の a.png も残り、その印も残る
        assert_eq!(
            fs::read_to_string(d.path().join("starred/a.png")).unwrap(),
            "OLD"
        );
        assert!(images[0].exists() && !images[1].exists());
        let src = MarksFile::load(d.path()).unwrap();
        assert_eq!(src.mark_of("a.png"), Some(Mark::Star));
        assert_eq!(src.mark_of("b.png"), None);
        let lines = summarize(&outcome);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains("a.png"));
    }

    #[test]
    fn same_name_made_after_planning_is_still_caught() {
        let d = TempDir::new("race");
        let images = vec![d.image("a.png")];
        let plan = plan(&images, &[Some(Mark::Star)]);
        fs::create_dir(d.path().join("starred")).unwrap();
        fs::write(d.path().join("starred/a.png"), "OLD").unwrap();
        let outcome = execute(&plan, NOW);
        assert!(outcome.moved.is_empty());
        assert_eq!(outcome.conflicts, vec!["a.png".to_string()]);
        assert_eq!(
            fs::read_to_string(d.path().join("starred/a.png")).unwrap(),
            "OLD"
        );
        assert!(images[0].exists());
    }

    #[test]
    fn existing_json_in_starred_is_kept_and_extended() {
        let d = TempDir::new("merge");
        let images = vec![d.image("b.png")];
        fs::create_dir(d.path().join("starred")).unwrap();
        write_marks(&d.path().join("starred"), &[("a.png", Mark::Star, 10)]);
        write_marks(d.path(), &[("b.png", Mark::Star, 20)]);
        execute(&plan(&images, &[Some(Mark::Star)]), NOW);
        let dst = MarksFile::load(&d.path().join("starred")).unwrap();
        assert_eq!(dst.entries().len(), 2);
        assert_eq!(dst.get("a.png").unwrap().info.seed, Some(10));
        assert_eq!(dst.get("b.png").unwrap().info.seed, Some(20));
    }

    #[test]
    fn missing_json_entry_still_gets_a_star_in_destination() {
        // 保存に失敗していて元の JSON に項目がなくても、★ は移し先に残る
        let d = TempDir::new("nojson");
        let images = vec![d.image("a.png")];
        let outcome = execute(&plan(&images, &[Some(Mark::Star)]), NOW);
        assert_eq!(outcome.moved.len(), 1);
        let dst = MarksFile::load(&d.path().join("starred")).unwrap();
        assert_eq!(dst.mark_of("a.png"), Some(Mark::Star));
    }

    #[test]
    fn broken_json_is_not_overwritten_but_images_still_move() {
        let d = TempDir::new("broken");
        let images = vec![d.image("a.png")];
        fs::create_dir(d.path().join("starred")).unwrap();
        fs::write(d.path().join("starred").join(FILE_NAME), "{ broken").unwrap();
        let outcome = execute(&plan(&images, &[Some(Mark::Star)]), NOW);
        assert_eq!(outcome.moved.len(), 1);
        assert_eq!(outcome.marks_errors.len(), 1);
        assert_eq!(
            fs::read_to_string(d.path().join("starred").join(FILE_NAME)).unwrap(),
            "{ broken"
        );
        assert!(summarize(&outcome).iter().any(|l| l.contains("印の記録")));
    }

    #[test]
    fn nothing_starred_does_nothing() {
        let d = TempDir::new("none");
        let images = vec![d.image("a.png"), d.image("b.png")];
        let marks = [None, Some(Mark::Reject)];
        assert_eq!(star_count(&marks), 0);
        let plan = plan(&images, &marks);
        assert_eq!(plan, Plan::default());
        let outcome = execute(&plan, NOW);
        assert!(outcome.moved.is_empty() && summarize(&outcome).is_empty());
        assert!(!d.path().join("starred").exists(), "フォルダも作らない");
        assert!(images.iter().all(|p| p.exists()));
    }

    #[test]
    fn each_image_goes_to_its_own_parent_starred() {
        let d = TempDir::new("two");
        fs::create_dir(d.path().join("x")).unwrap();
        fs::create_dir(d.path().join("y")).unwrap();
        let images = vec![d.image("x/a.png"), d.image("y/a.png")];
        let plan = plan(&images, &[Some(Mark::Star), Some(Mark::Star)]);
        assert_eq!(plan.destinations().len(), 2);
        let outcome = execute(&plan, NOW);
        assert_eq!(outcome.moved.len(), 2);
        assert!(d.path().join("x/starred/a.png").exists());
        assert!(d.path().join("y/starred/a.png").exists());
    }

    #[test]
    fn summary_lists_a_few_names() {
        let outcome = Outcome {
            conflicts: ["a", "b", "c", "d", "e"].map(String::from).to_vec(),
            ..Outcome::default()
        };
        let lines = summarize(&outcome);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("a、b、c ほか 2 枚"));
    }
}
