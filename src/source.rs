//! 開く対象のパスの並びから、表示する画像の一覧を作る（単位9）。GTK には依存しない。
//!
//! - ファイルはそのまま（拡張子は見ない。選んだものは、読めなければマスに理由が出る）
//! - フォルダは、中の画像だけを自然順で並べて、フォルダの位置に展開する（サブフォルダは見ない）
//! - 対象は拡張子で決める（`IMAGE_EXTENSIONS`）。隠しファイル（`.` で始まる名前）は除く

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

/// フォルダの中で画像とみなす拡張子（小文字。大文字小文字は区別しない）
pub const IMAGE_EXTENSIONS: [&str; 10] = [
    "png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff", "avif", "jxl",
];

/// 拡張子が `IMAGE_EXTENSIONS` のどれかか
pub fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|known| known.eq_ignore_ascii_case(ext))
        })
}

/// 開く対象（ファイルとフォルダが混ざってよい）を、表示する画像の並びにする。
/// 渡された順を保ち、フォルダはその場で中の画像に展開する。
/// 開けないフォルダは、画像がなかったものとして扱う
pub fn collect_images(inputs: &[PathBuf]) -> Vec<PathBuf> {
    let mut images = Vec::new();
    for path in inputs {
        if path.is_dir() {
            images.extend(list_folder(path));
        } else {
            images.push(path.clone());
        }
    }
    images
}

/// フォルダの直下にある画像を自然順で返す（サブフォルダの中は見ない）
fn list_folder(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut images: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            let hidden = path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'));
            !hidden && path.is_file() && is_image_path(path)
        })
        .collect();
    images.sort_by(|a, b| natural_cmp(&file_name(a), &file_name(b)));
    images
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// 名前を「数字の並び」と「それ以外」に分けた1片。数字は数として比べる
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    /// 先頭の 0 を除いた数字（桁数, 数字）。桁数が多いほど大きい。長い数字でも溢れない
    Number(usize, String),
    /// 小文字にした文字
    Text(String),
}

fn pieces(name: &str) -> Vec<Piece> {
    let mut result = Vec::new();
    let mut rest = name;
    while let Some(first) = rest.chars().next() {
        let is_digit = first.is_ascii_digit();
        let end = rest
            .find(|c: char| c.is_ascii_digit() != is_digit)
            .unwrap_or(rest.len());
        let (head, tail) = rest.split_at(end);
        result.push(if is_digit {
            let digits = head.trim_start_matches('0');
            Piece::Number(digits.len(), digits.to_owned())
        } else {
            Piece::Text(head.to_lowercase())
        });
        rest = tail;
    }
    result
}

/// 自然順の比べ方。数字は数として（2 < 10）、文字は大文字小文字を区別せず比べる。
/// どれも同じなら（`01` と `1`、`A` と `a`）、元の文字で決めて、順番がいつも同じになるようにする
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    pieces(a).cmp(&pieces(b)).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = names.iter().map(|s| (*s).to_owned()).collect();
        v.sort_by(|a, b| natural_cmp(a, b));
        v
    }

    #[test]
    fn numbers_compare_as_numbers() {
        assert_eq!(natural_cmp("2.png", "10.png"), Ordering::Less);
        assert_eq!(natural_cmp("10.png", "2.png"), Ordering::Greater);
        assert_eq!(
            sorted(&["a10", "a9", "a1", "a100"]),
            ["a1", "a9", "a10", "a100"]
        );
    }

    #[test]
    fn comfyui_names_sort_by_number() {
        assert_eq!(
            natural_cmp("ComfyUI_00009_.png", "ComfyUI_00010_.png"),
            Ordering::Less
        );
        assert_eq!(
            sorted(&[
                "ComfyUI_00010_.png",
                "ComfyUI_00002_.png",
                "ComfyUI_00009_.png"
            ]),
            [
                "ComfyUI_00002_.png",
                "ComfyUI_00009_.png",
                "ComfyUI_00010_.png"
            ]
        );
    }

    #[test]
    fn text_ignores_case_and_ties_are_stable() {
        assert_eq!(natural_cmp("a.png", "B.png"), Ordering::Less);
        // 数として同じ・字として同じでも、順番はいつも同じ
        assert_eq!(natural_cmp("01.png", "1.png"), Ordering::Less);
        assert_eq!(natural_cmp("A.png", "a.png"), Ordering::Less);
        assert_eq!(natural_cmp("a.png", "a.png"), Ordering::Equal);
    }

    #[test]
    fn very_long_numbers_do_not_overflow() {
        let small = "x99999999999999999999999999999999.png";
        let big = "x100000000000000000000000000000000.png";
        assert_eq!(natural_cmp(small, big), Ordering::Less);
    }

    #[test]
    fn zeros_only_number_is_smallest() {
        assert_eq!(natural_cmp("a0", "a1"), Ordering::Less);
        assert_eq!(natural_cmp("a000", "a1"), Ordering::Less);
        assert_eq!(natural_cmp("a", "a0"), Ordering::Less);
    }

    #[test]
    fn extension_check_ignores_case() {
        assert!(is_image_path(Path::new("a.PNG")));
        assert!(is_image_path(Path::new("dir/b.JpEg")));
        assert!(is_image_path(Path::new("c.tiff")));
        assert!(!is_image_path(Path::new("notes.txt")));
        assert!(!is_image_path(Path::new("png")));
        assert!(!is_image_path(Path::new("archive.png.zip")));
    }

    /// テストごとに別の一時フォルダを作る（終わったら消す）
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("mikurabe-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn touch(&self, relative: &str) -> PathBuf {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"").unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn names(paths: &[PathBuf]) -> Vec<String> {
        paths.iter().map(|p| file_name(p)).collect()
    }

    #[test]
    fn folder_lists_only_images_in_natural_order() {
        let dir = TempDir::new("folder");
        for name in [
            "ComfyUI_00010_.png",
            "ComfyUI_00009_.png",
            "ComfyUI_00002_.PNG",
            "photo.jpg",
            "readme.txt",
            "noext",
            ".hidden.png",
            "sub/inner.png",
        ] {
            dir.touch(name);
        }
        let images = collect_images(std::slice::from_ref(&dir.0));
        assert_eq!(
            names(&images),
            [
                "ComfyUI_00002_.PNG",
                "ComfyUI_00009_.png",
                "ComfyUI_00010_.png",
                "photo.jpg"
            ]
        );
    }

    #[test]
    fn files_stay_as_given_and_folders_expand_in_place() {
        let dir = TempDir::new("mixed");
        let z = dir.touch("z.png");
        let note = dir.touch("note.txt");
        dir.touch("folder/2.png");
        dir.touch("folder/10.png");
        let folder = dir.0.join("folder");
        // ファイルは拡張子に関係なくそのまま。順番は渡した順
        let images = collect_images(&[z.clone(), folder, note.clone()]);
        assert_eq!(names(&images), ["z.png", "2.png", "10.png", "note.txt"]);
    }

    #[test]
    fn empty_or_missing_folder_gives_nothing() {
        let dir = TempDir::new("empty");
        assert!(collect_images(std::slice::from_ref(&dir.0)).is_empty());
        assert!(collect_images(&[]).is_empty());
    }
}
