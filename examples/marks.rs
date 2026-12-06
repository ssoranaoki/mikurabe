//! 確かめ用: `cargo run --example marks -- a.png b.png [--write]`
//! 渡した画像に ★ を付けたとして、その親フォルダの `mikurabe-marks.json` に入る JSON を出す。
//! `--write` を付けたときだけ、実際にフォルダへ書く（付けなければ画面に出すだけ）。

#[allow(dead_code)]
#[path = "../src/comfy.rs"]
mod comfy;
#[allow(dead_code)] // 画面（mark_book.rs）が使う分は、この example では使わない
#[path = "../src/marks.rs"]
mod marks;
#[allow(dead_code)]
#[path = "../src/meta.rs"]
mod meta;
#[allow(dead_code)]
#[path = "../src/source.rs"]
mod source;

use std::path::PathBuf;

fn main() {
    let mut write = false;
    let mut images: Vec<PathBuf> = Vec::new();
    for a in std::env::args().skip(1) {
        if a == "--write" {
            write = true;
        } else {
            images.push(PathBuf::from(a));
        }
    }
    if images.is_empty() {
        eprintln!("使い方: cargo run --example marks -- a.png [b.png ...] [--write]");
        std::process::exit(2);
    }
    let now = marks::now_rfc3339();
    let mut store = marks::MarksStore::new();
    for img in &images {
        let meta = comfy::ComfyMeta::read(img);
        let size = std::fs::metadata(img).ok().map(|m| m.len());
        let info = marks::ItemInfo::from_comfy(&meta, None, size);
        if let Err(e) = store.toggle(img, marks::Mark::Star, &now, Some(info)) {
            eprintln!("{}: {e}", img.display());
            std::process::exit(1);
        }
    }
    let mut folders: Vec<PathBuf> = Vec::new();
    for img in &images {
        let folder = marks::folder_of(img);
        if folders.contains(&folder) {
            continue;
        }
        let file = store.file_for(img).unwrap();
        println!("# {}", file.path().display());
        println!(
            "{}",
            serde_json::to_string_pretty(&file.to_json(&now)).unwrap()
        );
        if write {
            match file.save(&now) {
                Ok(()) => eprintln!("書きました: {}", file.path().display()),
                Err(e) => eprintln!("書けませんでした: {e}"),
            }
        }
        folders.push(folder);
    }
}
