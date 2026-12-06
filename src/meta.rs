//! PNG のテキストチャンク（tEXt / zTXt / iTXt）から ComfyUI の `prompt` と `workflow` を取り出す。
//! GTK に依存しない。絵のデータは展開しない。

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use png::{Decoder, Info};

/// 拾うキーワード
pub const KEYWORDS: [&str; 2] = ["prompt", "workflow"];

/// zTXt・iTXt を広げるときの上限（壊れた・悪意あるデータで膨らまないように）
const TEXT_LIMIT: usize = 64 * 1024 * 1024;

/// PNG のテキストから `prompt` と `workflow` を読み、(キーワード, 本文) を見つけた順に返す。
/// PNG でない・開けない・テキストが無いときは空。
///
/// まず `read_info()`（最初の IDAT まで）で読み、`prompt` が無ければ `finish()` で
/// IDAT の後ろのチャンクも読んで見直す。
pub fn read_png_texts(path: &Path) -> Vec<(String, String)> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let Ok(mut reader) = Decoder::new(BufReader::new(file)).read_info() else {
        return Vec::new();
    };
    let found = collect(reader.info());
    if found.iter().any(|(k, _)| k == "prompt") {
        return found;
    }
    // IDAT の後ろの tEXt 用。途中で切れた PNG などで失敗したら、読めた分だけ使う
    let _ = reader.finish();
    collect(reader.info())
}

fn collect(info: &Info<'_>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let wanted = |k: &str| KEYWORDS.contains(&k);
    for c in &info.uncompressed_latin1_text {
        if wanted(&c.keyword) {
            out.push((c.keyword.clone(), c.text.clone()));
        }
    }
    for c in &info.compressed_latin1_text {
        if wanted(&c.keyword) {
            let mut c = c.clone();
            if c.decompress_text_with_limit(TEXT_LIMIT).is_ok()
                && let Ok(t) = c.get_text()
            {
                out.push((c.keyword.clone(), t));
            }
        }
    }
    for c in &info.utf8_text {
        if wanted(&c.keyword) {
            let mut c = c.clone();
            if c.decompress_text_with_limit(TEXT_LIMIT).is_ok()
                && let Ok(t) = c.get_text()
            {
                out.push((c.keyword.clone(), t));
            }
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod test_png {
    //! テスト用に、テキスト入りの小さな PNG をメモリで作る
    pub enum Kind {
        Text,
        ZText,
        IText,
    }

    pub fn make(texts: &[(Kind, &str, &str)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, 2, 2);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        for (kind, k, v) in texts {
            match kind {
                Kind::Text => enc
                    .add_text_chunk((*k).to_string(), (*v).to_string())
                    .unwrap(),
                Kind::ZText => enc
                    .add_ztxt_chunk((*k).to_string(), (*v).to_string())
                    .unwrap(),
                Kind::IText => enc
                    .add_itxt_chunk((*k).to_string(), (*v).to_string())
                    .unwrap(),
            }
        }
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[0, 1, 2, 3]).unwrap();
        w.finish().unwrap();
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
        }
        !c
    }

    /// IEND の直前（IDAT の後ろ）に tEXt を1つ差し込む
    pub fn insert_text_before_iend(png: &[u8], key: &str, text: &str) -> Vec<u8> {
        let iend = png.len() - 12;
        let mut body = Vec::new();
        body.extend_from_slice(b"tEXt");
        body.extend_from_slice(key.as_bytes());
        body.push(0);
        body.extend_from_slice(text.as_bytes());
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&((body.len() - 4) as u32).to_be_bytes());
        chunk.extend_from_slice(&body);
        chunk.extend_from_slice(&crc32(&body).to_be_bytes());
        let mut out = png[..iend].to_vec();
        out.extend_from_slice(&chunk);
        out.extend_from_slice(&png[iend..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::test_png::{Kind, insert_text_before_iend, make};
    use super::*;

    fn read_bytes(name: &str, bytes: &[u8]) -> Vec<(String, String)> {
        let dir = std::env::temp_dir().join(format!("mikurabe-meta-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        let r = read_png_texts(&p);
        let _ = std::fs::remove_file(&p);
        r
    }

    #[test]
    fn reads_text_ztxt_itxt() {
        let png = make(&[
            (Kind::Text, "prompt", "{\"a\":1}"),
            (Kind::ZText, "workflow", "{\"b\":2}"),
            (Kind::IText, "other", "無視される"),
        ]);
        let r = read_bytes("a.png", &png);
        assert_eq!(
            r,
            vec![
                ("prompt".to_string(), "{\"a\":1}".to_string()),
                ("workflow".to_string(), "{\"b\":2}".to_string())
            ]
        );
    }

    #[test]
    fn reads_itxt_utf8() {
        let png = make(&[(Kind::IText, "prompt", "日本語のプロンプト")]);
        let r = read_bytes("b.png", &png);
        assert_eq!(
            r,
            vec![("prompt".to_string(), "日本語のプロンプト".to_string())]
        );
    }

    #[test]
    fn reads_text_after_idat() {
        let png = make(&[]);
        let png = insert_text_before_iend(&png, "prompt", "after");
        let r = read_bytes("c.png", &png);
        assert_eq!(r, vec![("prompt".to_string(), "after".to_string())]);
    }

    #[test]
    fn no_text_or_not_png_is_empty() {
        assert!(read_bytes("d.png", &make(&[])).is_empty());
        assert!(read_bytes("e.png", b"not a png at all").is_empty());
        assert!(read_png_texts(Path::new("/nonexistent/x.png")).is_empty());
    }
}
