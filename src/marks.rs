//! 印（★・×）のデータと `mikurabe-marks.json`。GTK・glib に依存しない。規則は docs/v0.2.md「3. 印のデータと JSON」。
//!
//! - 印は画像のあるフォルダの `mikurabe-marks.json` に、画像ごとの名前（basename）で書く
//! - 印のある画像だけを書く。知らない欄・読めない項目は消さずにそのまま書き戻す
//! - 壊れた JSON・知らない schema は上書きしない（`load` がエラーを返す）
//! - 書き込みは一時ファイル → sync_all → rename（途中で落ちても前の JSON が残る）
//! - 時刻は呼ぶ側が文字列で渡す（`now_rfc3339` は std だけで作った UTC の文字列）
//!
//! 画面からは mark_book.rs 経由で使う。

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::comfy::ComfyMeta;
use crate::source::natural_cmp;

pub const SCHEMA: &str = "mikurabe.marks/1";
pub const FILE_NAME: &str = "mikurabe-marks.json";
const TMP_NAME: &str = ".mikurabe-marks.json.tmp";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Star,
    Reject,
}

impl Mark {
    /// JSON の値（機械が読める値。表示用の記号ではない）
    pub fn as_str(self) -> &'static str {
        match self {
            Mark::Star => "star",
            Mark::Reject => "reject",
        }
    }

    pub fn parse(s: &str) -> Option<Mark> {
        match s {
            "star" => Some(Mark::Star),
            "reject" => Some(Mark::Reject),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub enum MarksError {
    Io(std::io::Error),
    /// JSON として読めない・形が違う（上書きしてはいけない）
    Broken(String),
    /// `schema` が知らない版（上書きしてはいけない）
    UnknownSchema(String),
}

impl fmt::Display for MarksError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MarksError::Io(e) => write!(f, "{e}"),
            MarksError::Broken(m) => write!(f, "{FILE_NAME} が壊れています: {m}"),
            MarksError::UnknownSchema(s) => {
                write!(f, "{FILE_NAME} の schema が知らない版です: {s}")
            }
        }
    }
}

impl std::error::Error for MarksError {}

impl From<std::io::Error> for MarksError {
    fn from(e: std::io::Error) -> Self {
        MarksError::Io(e)
    }
}

/// 印と一緒に書く、画像から読めたもの。読めなかったものは None（JSON では null。空文字にしない）
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemInfo {
    pub seed: Option<u64>,
    pub prompt: Option<String>,
    pub negative_prompt: Option<String>,
    pub model: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub file_size_bytes: Option<u64>,
    pub source_keys: Vec<String>,
}

impl ItemInfo {
    /// ComfyUI のメタデータと、寸法・ファイルサイズから作る
    pub fn from_comfy(
        meta: &ComfyMeta,
        size: Option<(u32, u32)>,
        file_size_bytes: Option<u64>,
    ) -> ItemInfo {
        ItemInfo {
            seed: meta.seed(),
            prompt: meta.prompt().map(str::to_string),
            negative_prompt: meta.negative().map(str::to_string),
            model: meta.models.first().cloned(),
            width: size.map(|s| s.0),
            height: size.map(|s| s.1),
            file_size_bytes,
            source_keys: meta.source_keys.clone(),
        }
    }
}

/// 印のある画像1枚分
#[derive(Debug, Clone, PartialEq)]
pub struct MarkEntry {
    /// フォルダからの名前（basename）
    pub file: String,
    pub mark: Mark,
    /// 印を付けた（変えた）時刻（RFC3339）
    pub marked_at: Option<String>,
    pub info: ItemInfo,
    /// 知らない欄（そのまま書き戻す）
    pub extra: Map<String, Value>,
}

impl MarkEntry {
    fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("file".into(), json!(self.file));
        m.insert("mark".into(), json!(self.mark.as_str()));
        m.insert("marked_at".into(), json!(self.marked_at));
        m.insert("seed".into(), json!(self.info.seed));
        m.insert("prompt".into(), json!(self.info.prompt));
        m.insert("negative_prompt".into(), json!(self.info.negative_prompt));
        m.insert("model".into(), json!(self.info.model));
        m.insert("width".into(), json!(self.info.width));
        m.insert("height".into(), json!(self.info.height));
        m.insert("file_size_bytes".into(), json!(self.info.file_size_bytes));
        m.insert("source_keys".into(), json!(self.info.source_keys));
        for (k, v) in &self.extra {
            m.entry(k.clone()).or_insert_with(|| v.clone());
        }
        Value::Object(m)
    }

    /// 読めないとき（`file` が文字列でない・`mark` が知らない値）は None
    fn from_json(v: &Value) -> Option<MarkEntry> {
        let obj = v.as_object()?;
        let file = obj.get("file")?.as_str()?.to_string();
        let mark = Mark::parse(obj.get("mark")?.as_str()?)?;
        let s = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
        let n = |k: &str| obj.get(k).and_then(Value::as_u64);
        let info = ItemInfo {
            seed: n("seed"),
            prompt: s("prompt"),
            negative_prompt: s("negative_prompt"),
            model: s("model"),
            width: n("width").and_then(|x| u32::try_from(x).ok()),
            height: n("height").and_then(|x| u32::try_from(x).ok()),
            file_size_bytes: n("file_size_bytes"),
            source_keys: obj
                .get("source_keys")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        };
        const KNOWN: [&str; 11] = [
            "file",
            "mark",
            "marked_at",
            "seed",
            "prompt",
            "negative_prompt",
            "model",
            "width",
            "height",
            "file_size_bytes",
            "source_keys",
        ];
        let extra = obj
            .iter()
            .filter(|(k, _)| !KNOWN.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        Some(MarkEntry {
            file,
            mark,
            marked_at: s("marked_at"),
            info,
            extra,
        })
    }
}

/// 1つのフォルダの `mikurabe-marks.json`
#[derive(Debug, Clone, PartialEq)]
pub struct MarksFile {
    folder: PathBuf,
    /// ファイル名の自然順
    entries: Vec<MarkEntry>,
    /// 読めなかった項目・同じ `file` の2つ目以降（そのまま書き戻す）
    unparsed: Vec<Value>,
    /// 最上位の知らない欄（`schema`・`updated_at`・`folder`・`items` 以外）
    extra: Map<String, Value>,
}

impl MarksFile {
    pub fn empty(folder: &Path) -> MarksFile {
        MarksFile {
            folder: folder.to_path_buf(),
            entries: Vec::new(),
            unparsed: Vec::new(),
            extra: Map::new(),
        }
    }

    pub fn path(&self) -> PathBuf {
        self.folder.join(FILE_NAME)
    }

    /// フォルダの JSON を読む。ファイルが無ければ空。壊れていたら Err（上書きしないこと）
    pub fn load(folder: &Path) -> Result<MarksFile, MarksError> {
        let path = folder.join(FILE_NAME);
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(MarksFile::empty(folder));
            }
            Err(e) => return Err(e.into()),
        };
        MarksFile::from_json_str(folder, &text)
    }

    pub fn from_json_str(folder: &Path, text: &str) -> Result<MarksFile, MarksError> {
        let value: Value =
            serde_json::from_str(text).map_err(|e| MarksError::Broken(e.to_string()))?;
        let Value::Object(mut obj) = value else {
            return Err(MarksError::Broken("最上位がオブジェクトではない".into()));
        };
        match obj.get("schema").and_then(Value::as_str) {
            Some(SCHEMA) => {}
            Some(other) => return Err(MarksError::UnknownSchema(other.to_string())),
            None => return Err(MarksError::UnknownSchema("(schema なし)".into())),
        }
        let items = match obj.remove("items") {
            Some(Value::Array(a)) => a,
            Some(_) => return Err(MarksError::Broken("items が配列ではない".into())),
            None => Vec::new(),
        };
        for k in ["schema", "updated_at", "folder"] {
            obj.remove(k);
        }
        let mut file = MarksFile {
            folder: folder.to_path_buf(),
            entries: Vec::new(),
            unparsed: Vec::new(),
            extra: obj,
        };
        for item in items {
            match MarkEntry::from_json(&item) {
                Some(e) if file.get(&e.file).is_none() => file.insert(e),
                _ => file.unparsed.push(item),
            }
        }
        Ok(file)
    }

    #[allow(dead_code)] // 単位5（starred/ へ移す）で使う。いまはテストだけ
    pub fn entries(&self) -> &[MarkEntry] {
        &self.entries
    }

    pub fn get(&self, file: &str) -> Option<&MarkEntry> {
        self.entries.iter().find(|e| e.file == file)
    }

    pub fn mark_of(&self, file: &str) -> Option<Mark> {
        self.get(file).map(|e| e.mark)
    }

    /// 同じ名前があれば置きかえ、自然順の位置に入れる
    pub fn insert(&mut self, entry: MarkEntry) {
        self.entries.retain(|e| e.file != entry.file);
        let pos = self
            .entries
            .partition_point(|e| natural_cmp(&e.file, &entry.file).is_lt());
        self.entries.insert(pos, entry);
    }

    pub fn remove(&mut self, file: &str) -> Option<MarkEntry> {
        let i = self.entries.iter().position(|e| e.file == file)?;
        Some(self.entries.remove(i))
    }

    /// 印を切りかえる。同じ印がすでにあれば外す・無ければ付ける・別の印なら入れかえる。
    /// `info` があれば画像から読めたものとして置きかえる（無ければ前のまま）。結果の印を返す
    pub fn toggle(
        &mut self,
        file: &str,
        mark: Mark,
        now: &str,
        info: Option<ItemInfo>,
    ) -> Option<Mark> {
        match self.get(file) {
            Some(e) if e.mark == mark => {
                self.remove(file);
                None
            }
            Some(e) => {
                let mut e = e.clone();
                e.mark = mark;
                e.marked_at = Some(now.to_string());
                if let Some(i) = info {
                    e.info = i;
                }
                self.insert(e);
                Some(mark)
            }
            None => {
                self.insert(MarkEntry {
                    file: file.to_string(),
                    mark,
                    marked_at: Some(now.to_string()),
                    info: info.unwrap_or_default(),
                    extra: Map::new(),
                });
                Some(mark)
            }
        }
    }

    /// 印のある画像の情報だけを置きかえる（後から読み終わったとき）。印が無ければ何もしない
    pub fn set_info(&mut self, file: &str, info: ItemInfo) -> bool {
        match self.entries.iter_mut().find(|e| e.file == file) {
            Some(e) => {
                e.info = info;
                true
            }
            None => false,
        }
    }

    /// 書き出す内容が何も無い（印も、残すべき知らない項目・欄も無い）
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.unparsed.is_empty() && self.extra.is_empty()
    }

    pub fn to_json(&self, updated_at: &str) -> Value {
        let mut m = Map::new();
        m.insert("schema".into(), json!(SCHEMA));
        m.insert("updated_at".into(), json!(updated_at));
        m.insert("folder".into(), json!(self.folder.to_string_lossy()));
        let items: Vec<Value> = self
            .entries
            .iter()
            .map(MarkEntry::to_json)
            .chain(self.unparsed.iter().cloned())
            .collect();
        m.insert("items".into(), Value::Array(items));
        for (k, v) in &self.extra {
            m.entry(k.clone()).or_insert_with(|| v.clone());
        }
        Value::Object(m)
    }

    /// 原子的に書く。何も残すものが無いときはファイルを消す（印の無いフォルダにファイルを残さない）
    pub fn save(&self, updated_at: &str) -> Result<(), MarksError> {
        let path = self.path();
        if self.is_empty() {
            return match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.into()),
            };
        }
        let mut text = serde_json::to_string_pretty(&self.to_json(updated_at))
            .map_err(|e| MarksError::Broken(e.to_string()))?;
        text.push('\n');
        write_atomic(&path, text.as_bytes())?;
        Ok(())
    }
}

/// 同じフォルダの一時ファイルに書く → sync_all → rename。失敗したら一時ファイルを消す
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_file_name(TMP_NAME);
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// 画像のパスから、その印の JSON を置くフォルダを決める（親フォルダ。相対パスでも同じ場所を指すよう、
/// 存在すれば canonicalize する）
pub fn folder_of(image: &Path) -> PathBuf {
    let parent = match image.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf())
}

/// 画像のパスから JSON の中の名前（basename）を決める
pub fn file_key(image: &Path) -> Option<String> {
    image.file_name().map(|n| n.to_string_lossy().into_owned())
}

/// フォルダごとの印の表。複数のフォルダの画像を混ぜて開いても、画像の親フォルダの JSON を使う。
/// 読めない JSON のフォルダは毎回 Err を返す（上書きしない）
#[derive(Debug, Default)]
pub struct MarksStore {
    files: HashMap<PathBuf, MarksFile>,
}

impl MarksStore {
    pub fn new() -> MarksStore {
        MarksStore::default()
    }

    /// 画像の親フォルダの `MarksFile`（まだ読んでいなければ読む）
    pub fn file_for(&mut self, image: &Path) -> Result<&mut MarksFile, MarksError> {
        let folder = folder_of(image);
        if !self.files.contains_key(&folder) {
            let loaded = MarksFile::load(&folder)?;
            self.files.insert(folder.clone(), loaded);
        }
        Ok(self
            .files
            .entry(folder)
            .or_insert_with_key(|k| MarksFile::empty(k)))
    }

    pub fn mark_of(&mut self, image: &Path) -> Result<Option<Mark>, MarksError> {
        let Some(key) = file_key(image) else {
            return Ok(None);
        };
        Ok(self.file_for(image)?.mark_of(&key))
    }

    /// 印を切りかえる（メモリの上だけ。保存は `save`）。結果の印を返す
    pub fn toggle(
        &mut self,
        image: &Path,
        mark: Mark,
        now: &str,
        info: Option<ItemInfo>,
    ) -> Result<Option<Mark>, MarksError> {
        let Some(key) = file_key(image) else {
            return Ok(None);
        };
        Ok(self.file_for(image)?.toggle(&key, mark, now, info))
    }

    pub fn set_info(&mut self, image: &Path, info: ItemInfo) -> Result<bool, MarksError> {
        let Some(key) = file_key(image) else {
            return Ok(false);
        };
        Ok(self.file_for(image)?.set_info(&key, info))
    }

    /// 画像の親フォルダの JSON を保存する
    pub fn save(&mut self, image: &Path, updated_at: &str) -> Result<(), MarksError> {
        self.file_for(image)?.save(updated_at)
    }
}

/// いまの時刻を UTC の RFC3339（`2026-12-06T10:00:00Z`）で返す（std だけ）
pub fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_unix_utc(secs)
}

/// Unix 秒 → `YYYY-MM-DDTHH:MM:SSZ`（日付は Howard Hinnant の civil_from_days）
pub fn format_unix_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const T1: &str = "2026-12-06T10:00:00Z";
    const T2: &str = "2026-12-06T11:00:00Z";

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let p =
                std::env::temp_dir().join(format!("mikurabe-marks-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            TempDir(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
        fn read(&self) -> String {
            fs::read_to_string(self.0.join(FILE_NAME)).unwrap()
        }
        fn names(&self) -> Vec<String> {
            let mut v: Vec<String> = fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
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
            prompt: Some("a cat".into()),
            model: Some("m".into()),
            width: Some(1024),
            height: Some(768),
            file_size_bytes: Some(1234),
            source_keys: vec!["prompt".into()],
            ..Default::default()
        }
    }

    #[test]
    fn toggle_sets_removes_and_switches() {
        let mut f = MarksFile::empty(Path::new("/x"));
        assert_eq!(f.toggle("a.png", Mark::Star, T1, None), Some(Mark::Star));
        assert_eq!(f.mark_of("a.png"), Some(Mark::Star));
        // 同じキーをもう一度 → 外れる
        assert_eq!(f.toggle("a.png", Mark::Star, T2, None), None);
        assert_eq!(f.mark_of("a.png"), None);
        assert!(f.entries().is_empty());
        // ★ から × へ（入れかわる。1つの画像に印は1つ）
        f.toggle("a.png", Mark::Star, T1, Some(info(7)));
        assert_eq!(
            f.toggle("a.png", Mark::Reject, T2, None),
            Some(Mark::Reject)
        );
        assert_eq!(f.entries().len(), 1);
        let e = f.get("a.png").unwrap();
        assert_eq!(e.mark, Mark::Reject);
        assert_eq!(e.marked_at.as_deref(), Some(T2));
        assert_eq!(e.info.seed, Some(7), "info を渡さなければ前のまま");
    }

    #[test]
    fn entries_stay_in_natural_order() {
        let mut f = MarksFile::empty(Path::new("/x"));
        for n in ["img10.png", "img2.png", "img1.png"] {
            f.toggle(n, Mark::Star, T1, None);
        }
        let names: Vec<_> = f.entries().iter().map(|e| e.file.as_str()).collect();
        assert_eq!(names, ["img1.png", "img2.png", "img10.png"]);
    }

    #[test]
    fn set_info_only_for_marked() {
        let mut f = MarksFile::empty(Path::new("/x"));
        assert!(!f.set_info("a.png", info(1)));
        f.toggle("a.png", Mark::Star, T1, None);
        assert!(f.set_info("a.png", info(1)));
        assert_eq!(f.get("a.png").unwrap().info.seed, Some(1));
    }

    #[test]
    fn save_then_load_gives_same() {
        let d = TempDir::new("roundtrip");
        let mut f = MarksFile::empty(d.path());
        f.toggle("b.png", Mark::Reject, T1, None);
        f.toggle("a.png", Mark::Star, T1, Some(info(123456789)));
        f.save(T2).unwrap();
        let g = MarksFile::load(d.path()).unwrap();
        assert_eq!(f, g);
        let v: Value = serde_json::from_str(&d.read()).unwrap();
        assert_eq!(v["schema"], SCHEMA);
        assert_eq!(v["updated_at"], T2);
        assert_eq!(v["items"][0]["file"], "a.png");
        assert_eq!(v["items"][0]["mark"], "star");
        assert_eq!(v["items"][0]["seed"], 123456789);
        assert_eq!(v["items"][1]["mark"], "reject");
        assert!(v["items"][1]["seed"].is_null(), "読めないシードは null");
        assert!(v["items"][1]["prompt"].is_null());
    }

    #[test]
    fn unknown_fields_and_other_files_survive() {
        let d = TempDir::new("unknown");
        let original = r#"{
          "schema": "mikurabe.marks/1",
          "updated_at": "2020-01-01T00:00:00Z",
          "folder": "/old",
          "note": "手で足したメモ",
          "items": [
            {"file": "other.png", "mark": "star", "seed": 5, "rating": 4, "memo": "良い"},
            {"file": "weird.png", "mark": "heart"},
            "not an object"
          ]
        }"#;
        fs::write(d.path().join(FILE_NAME), original).unwrap();
        let mut f = MarksFile::load(d.path()).unwrap();
        // 今回開いたのは a.png だけ
        f.toggle("a.png", Mark::Reject, T1, None);
        f.save(T2).unwrap();

        let v: Value = serde_json::from_str(&d.read()).unwrap();
        assert_eq!(v["note"], "手で足したメモ");
        assert_eq!(v["updated_at"], T2);
        let items = v["items"].as_array().unwrap();
        assert_eq!(items.len(), 4);
        let other = items.iter().find(|i| i["file"] == "other.png").unwrap();
        assert_eq!(other["mark"], "star");
        assert_eq!(other["seed"], 5);
        assert_eq!(other["rating"], 4);
        assert_eq!(other["memo"], "良い");
        assert!(items.iter().any(|i| i["file"] == "a.png"));
        assert!(items.iter().any(|i| i["mark"] == "heart"));
        assert!(items.iter().any(|i| i == "not an object"));
    }

    #[test]
    fn broken_json_is_error_and_untouched() {
        let d = TempDir::new("broken");
        fs::write(d.path().join(FILE_NAME), "{ broken").unwrap();
        assert!(matches!(
            MarksFile::load(d.path()),
            Err(MarksError::Broken(_))
        ));
        // store 経由でも毎回エラー。ファイルはそのまま
        let mut store = MarksStore::new();
        let img = d.path().join("a.png");
        assert!(store.toggle(&img, Mark::Star, T1, None).is_err());
        assert!(store.save(&img, T1).is_err());
        assert_eq!(d.read(), "{ broken");
        for bad in ["[]", "null", r#"{"schema":"mikurabe.marks/1","items":5}"#] {
            assert!(
                matches!(
                    MarksFile::from_json_str(d.path(), bad),
                    Err(MarksError::Broken(_))
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn unknown_schema_is_error() {
        let d = TempDir::new("schema");
        for s in [
            r#"{"schema":"mikurabe.marks/2","items":[]}"#,
            r#"{"items":[]}"#,
        ] {
            assert!(
                matches!(
                    MarksFile::from_json_str(d.path(), s),
                    Err(MarksError::UnknownSchema(_))
                ),
                "{s}"
            );
        }
    }

    #[test]
    fn missing_file_is_empty() {
        let d = TempDir::new("missing");
        let f = MarksFile::load(d.path()).unwrap();
        assert!(f.is_empty());
    }

    #[test]
    fn no_tmp_file_left_and_empty_removes_file() {
        let d = TempDir::new("atomic");
        let mut f = MarksFile::empty(d.path());
        f.toggle("a.png", Mark::Star, T1, None);
        f.save(T1).unwrap();
        f.toggle("a.png", Mark::Reject, T2, None);
        f.save(T2).unwrap();
        assert_eq!(d.names(), [FILE_NAME]);
        // 印が無くなったらファイルを消す
        f.toggle("a.png", Mark::Reject, T2, None);
        f.save(T2).unwrap();
        assert!(d.names().is_empty());
        // 無いファイルを消そうとしてもエラーにしない
        f.save(T2).unwrap();
    }

    #[test]
    fn failed_write_keeps_old_and_cleans_tmp() {
        let d = TempDir::new("fail");
        // JSON の場所がフォルダだと rename できない
        fs::create_dir(d.path().join(FILE_NAME)).unwrap();
        let mut f = MarksFile::empty(d.path());
        f.toggle("a.png", Mark::Star, T1, None);
        assert!(f.save(T1).is_err());
        assert_eq!(d.names(), [FILE_NAME], "一時ファイルが残らない");
    }

    #[test]
    fn empty_but_with_unknown_fields_keeps_file() {
        let d = TempDir::new("keep");
        fs::write(
            d.path().join(FILE_NAME),
            r#"{"schema":"mikurabe.marks/1","note":"x","items":[]}"#,
        )
        .unwrap();
        let f = MarksFile::load(d.path()).unwrap();
        f.save(T1).unwrap();
        assert!(d.read().contains("\"note\""));
    }

    #[test]
    fn store_routes_images_to_their_folder() {
        let a = TempDir::new("store-a");
        let b = TempDir::new("store-b");
        let mut store = MarksStore::new();
        let ia = a.path().join("x.png");
        let ib = b.path().join("x.png");
        let ib2 = b.path().join("y.png");
        store.toggle(&ia, Mark::Star, T1, None).unwrap();
        store.toggle(&ib, Mark::Reject, T1, None).unwrap();
        store.toggle(&ib2, Mark::Star, T1, None).unwrap();
        store.save(&ia, T1).unwrap();
        store.save(&ib, T1).unwrap();
        assert_eq!(store.mark_of(&ia).unwrap(), Some(Mark::Star));
        assert_eq!(store.mark_of(&ib).unwrap(), Some(Mark::Reject));
        let fa = MarksFile::load(a.path()).unwrap();
        let fb = MarksFile::load(b.path()).unwrap();
        assert_eq!(fa.entries().len(), 1);
        assert_eq!(fb.entries().len(), 2);
        assert_eq!(fa.mark_of("x.png"), Some(Mark::Star));
        assert_eq!(fb.mark_of("x.png"), Some(Mark::Reject));
        // 新しい store（開き直し）でも印が戻る
        let mut again = MarksStore::new();
        assert_eq!(again.mark_of(&ib2).unwrap(), Some(Mark::Star));
    }

    #[test]
    fn folder_and_key_from_path() {
        assert_eq!(file_key(Path::new("/a/b/c.png")).as_deref(), Some("c.png"));
        assert_eq!(
            folder_of(Path::new("/nonexistent-dir/c.png")),
            Path::new("/nonexistent-dir")
        );
        // 相対パスの親が無いとき（カレント）も同じ場所になる
        assert_eq!(
            folder_of(Path::new("c.png")),
            folder_of(Path::new("./c.png"))
        );
    }

    #[test]
    fn rfc3339_utc() {
        assert_eq!(format_unix_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_unix_utc(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(format_unix_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(
            format_unix_utc(1_780_000_000 + 86_400),
            "2026-05-29T20:26:40Z"
        );
        let now = now_rfc3339();
        assert_eq!(now.len(), 20);
        assert!(now.ends_with('Z'));
    }
}
