//! ComfyUI の `prompt`（API 形式のグラフ JSON）をたどって、シード・プロンプト・モデル名を探す。
//! GTK に依存しない。規則は docs/v0.2.md「1. メタデータの読み方」。
//!
//! グラフは `{ "ノードid": { "class_type": ..., "inputs": { 名前: 値 } } }`。
//! 値がリンクのときは `["ノードid", 出力番号]`。

use std::collections::{HashSet, VecDeque};
use std::path::Path;

use serde_json::{Map, Value};

use crate::meta;

/// 上流をたどる深さの上限（案）
const MAX_DEPTH: usize = 16;

/// 読み取った結果。見つからないものは空（空文字にはしない）。
/// 複数あるときは違う値を全部持ち、代表は先頭（ノード id を数として小さい順。案）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComfyMeta {
    pub seeds: Vec<u64>,
    pub prompts: Vec<String>,
    pub negatives: Vec<String>,
    pub models: Vec<String>,
    /// 見つかったテキストのキーワード（`prompt`・`workflow`）
    pub source_keys: Vec<String>,
}

impl ComfyMeta {
    pub fn seed(&self) -> Option<u64> {
        self.seeds.first().copied()
    }
    pub fn prompt(&self) -> Option<&str> {
        self.prompts.first().map(String::as_str)
    }
    pub fn negative(&self) -> Option<&str> {
        self.negatives.first().map(String::as_str)
    }
    #[allow(dead_code)] // examples/meta.rs とテストが使う（アプリ本体は models を直接読む）
    pub fn model(&self) -> Option<&str> {
        self.models.first().map(String::as_str)
    }

    /// PNG ファイルから読む。PNG でない・テキストが無い・JSON が壊れているときは空の結果
    pub fn read(path: &Path) -> ComfyMeta {
        Self::from_texts(&meta::read_png_texts(path))
    }

    /// (キーワード, 本文) の並びから作る
    pub fn from_texts(texts: &[(String, String)]) -> ComfyMeta {
        let mut out = ComfyMeta::default();
        for (k, _) in texts {
            if !out.source_keys.contains(k) {
                out.source_keys.push(k.clone());
            }
        }
        if let Some((_, body)) = texts.iter().find(|(k, _)| k == "prompt") {
            out.fill_from_graph(body);
        }
        out
    }

    /// `prompt` の JSON 文字列から作る（テスト用）
    #[cfg(test)]
    pub fn from_prompt_json(json: &str) -> ComfyMeta {
        let mut out = ComfyMeta {
            source_keys: vec!["prompt".to_string()],
            ..Default::default()
        };
        out.fill_from_graph(json);
        out
    }

    fn fill_from_graph(&mut self, json: &str) {
        let Ok(value) = serde_json::from_str::<Value>(json) else {
            return;
        };
        let Some(map) = value.as_object() else {
            return;
        };
        let graph = Graph::new(map);

        self.seeds = graph.seeds();

        let samplers = graph.samplers();
        if samplers.is_empty() {
            // サンプラー系が無いとき（API ノードなど）: 文字列の入力 `prompt` を持つノード
            if let Some(node) = graph.prompt_node() {
                push_unique(&mut self.prompts, str_input(node, "prompt"));
                let model = str_input(node, "model").or_else(|| str_field(node, "class_type"));
                push_unique(&mut self.models, model);
            }
            return;
        }
        for (_, node) in &samplers {
            // BasicGuider は positive ではなく conditioning を持つ
            let pos_key = if node.inputs().get("positive").is_some() {
                "positive"
            } else {
                "conditioning"
            };
            push_unique(&mut self.prompts, graph.find_from(node, pos_key, pick_text));
            push_unique(
                &mut self.negatives,
                graph.find_from(node, "negative", pick_text),
            );
            push_unique(&mut self.models, graph.find_from(node, "model", pick_model));
        }
    }
}

fn push_unique<T: PartialEq>(v: &mut Vec<T>, item: Option<T>) {
    if let Some(item) = item
        && !v.contains(&item)
    {
        v.push(item);
    }
}

/// ノード（`class_type` と `inputs` を持つ JSON オブジェクト）
#[derive(Clone, Copy)]
struct Node<'a>(&'a Value);

impl<'a> Node<'a> {
    fn inputs(&self) -> &'a Map<String, Value> {
        static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
        self.0
            .get("inputs")
            .and_then(Value::as_object)
            .unwrap_or_else(|| EMPTY.get_or_init(Map::new))
    }
}

fn str_input(node: Node<'_>, key: &str) -> Option<String> {
    node.inputs().get(key)?.as_str().map(str::to_string)
}

fn str_field(node: Node<'_>, key: &str) -> Option<String> {
    node.0.get(key)?.as_str().map(str::to_string)
}

/// リンク `["id", n]` の id。数字の id も受け付ける
fn link_id(v: &Value) -> Option<String> {
    let a = v.as_array()?;
    if a.len() != 2 || !a[1].is_u64() {
        return None;
    }
    match &a[0] {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

struct Graph<'a> {
    /// ノード id を数として小さい順（数でないものは後ろ、文字列順）
    nodes: Vec<(&'a str, Node<'a>)>,
}

impl<'a> Graph<'a> {
    fn new(map: &'a Map<String, Value>) -> Self {
        let mut nodes: Vec<(&str, Node)> = map
            .iter()
            .filter(|(_, v)| v.is_object())
            .map(|(k, v)| (k.as_str(), Node(v)))
            .collect();
        nodes.sort_by(|a, b| {
            let ka = (a.0.parse::<u64>().is_err(), a.0.parse::<u64>().ok(), a.0);
            let kb = (b.0.parse::<u64>().is_err(), b.0.parse::<u64>().ok(), b.0);
            ka.cmp(&kb)
        });
        Graph { nodes }
    }

    fn get(&self, id: &str) -> Option<Node<'a>> {
        self.nodes.iter().find(|(k, _)| *k == id).map(|(_, n)| *n)
    }

    /// 値が整数ならそれ。リンクなら1段だけたどり、先の `seed`・`noise_seed`・`value` の順
    fn resolve_u64(&self, v: &Value) -> Option<u64> {
        if let Some(n) = v.as_u64() {
            return Some(n);
        }
        let target = self.get(&link_id(v)?)?;
        ["seed", "noise_seed", "value"]
            .iter()
            .find_map(|k| target.inputs().get(*k)?.as_u64())
    }

    /// 入力 `seed` か `noise_seed` を持つノードを全部集める
    fn seeds(&self) -> Vec<u64> {
        let mut out = Vec::new();
        for (_, node) in &self.nodes {
            let inputs = node.inputs();
            let v = ["seed", "noise_seed"]
                .iter()
                .find_map(|k| inputs.get(*k))
                .and_then(|v| self.resolve_u64(v));
            push_unique(&mut out, v);
        }
        out
    }

    /// サンプラー系: 入力 `positive` を持つもの（KSampler・KSamplerAdvanced・SamplerCustom・CFGGuider）と、
    /// `conditioning` を持つ BasicGuider
    fn samplers(&self) -> Vec<(&'a str, Node<'a>)> {
        self.nodes
            .iter()
            .filter(|(_, n)| {
                n.inputs().contains_key("positive")
                    || (str_field(*n, "class_type").as_deref() == Some("BasicGuider")
                        && n.inputs().contains_key("conditioning"))
            })
            .copied()
            .collect()
    }

    /// 文字列の入力 `prompt` を持つ最初のノード
    fn prompt_node(&self) -> Option<Node<'a>> {
        self.nodes
            .iter()
            .find(|(_, n)| n.inputs().get("prompt").is_some_and(Value::is_string))
            .map(|(_, n)| *n)
    }

    /// `start` の入力 `key` のリンクを上流へ幅優先でたどり、`pick` が値を返した最初のノードの値を返す。
    /// 訪れたノードを覚えて輪を避け、深さは MAX_DEPTH まで。
    /// 途中のノードが入力 `key` を持つときはそれだけを進む（ControlNet のように positive と negative を
    /// 両方通すノードで取り違えないため）。持たなければ全てのリンクを進む。
    fn find_from(
        &self,
        start: &Node<'a>,
        key: &str,
        pick: fn(&Graph<'a>, Node<'a>) -> Option<String>,
    ) -> Option<String> {
        let first = link_id(start.inputs().get(key)?)?;
        let mut seen: HashSet<String> = HashSet::new();
        let mut queue: VecDeque<(String, usize)> = VecDeque::new();
        queue.push_back((first, 1));
        while let Some((id, depth)) = queue.pop_front() {
            if depth > MAX_DEPTH || !seen.insert(id.clone()) {
                continue;
            }
            let Some(node) = self.get(&id) else {
                continue;
            };
            if let Some(found) = pick(self, node) {
                return Some(found);
            }
            let inputs = node.inputs();
            if let Some(next) = inputs.get(key).and_then(link_id) {
                queue.push_back((next, depth + 1));
            } else {
                for v in inputs.values() {
                    if let Some(next) = link_id(v) {
                        queue.push_back((next, depth + 1));
                    }
                }
            }
        }
        None
    }
}

/// CLIPTextEncode など: 入力 `text` が文字列ならそれ。リンクなら、先の文字列の入力
fn pick_text(g: &Graph<'_>, node: Node<'_>) -> Option<String> {
    let t = node.inputs().get("text")?;
    if let Some(s) = t.as_str() {
        return Some(s.to_string());
    }
    let target = g.get(&link_id(t)?)?;
    ["text", "value", "string"]
        .iter()
        .find_map(|k| str_input(target, k))
}

/// CheckpointLoaderSimple の `ckpt_name`、または `unet_name`
fn pick_model(_g: &Graph<'_>, node: Node<'_>) -> Option<String> {
    str_input(node, "ckpt_name").or_else(|| str_input(node, "unet_name"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::test_png::{Kind, make};

    const BASIC: &str = r#"{
      "3": {"class_type":"KSampler","inputs":{"seed":123456789,"steps":20,
            "model":["4",0],"positive":["6",0],"negative":["7",0],"latent_image":["5",0]}},
      "4": {"class_type":"CheckpointLoaderSimple","inputs":{"ckpt_name":"sdxl_base.safetensors"}},
      "6": {"class_type":"CLIPTextEncode","inputs":{"text":"a cat","clip":["4",1]}},
      "7": {"class_type":"CLIPTextEncode","inputs":{"text":"blurry","clip":["4",1]}},
      "5": {"class_type":"EmptyLatentImage","inputs":{"width":512,"height":512,"batch_size":1}}
    }"#;

    #[test]
    fn ksampler_basic() {
        let m = ComfyMeta::from_prompt_json(BASIC);
        assert_eq!(m.seed(), Some(123456789));
        assert_eq!(m.prompt(), Some("a cat"));
        assert_eq!(m.negative(), Some("blurry"));
        assert_eq!(m.model(), Some("sdxl_base.safetensors"));
        assert_eq!(m.seeds.len(), 1);
    }

    #[test]
    fn ksampler_advanced_noise_seed() {
        let j = BASIC
            .replace("KSampler\"", "KSamplerAdvanced\"")
            .replace("\"seed\":123456789", "\"noise_seed\":42");
        let m = ComfyMeta::from_prompt_json(&j);
        assert_eq!(m.seed(), Some(42));
        assert_eq!(m.prompt(), Some("a cat"));
    }

    #[test]
    fn seed_via_link() {
        let j = BASIC
            .replace("\"seed\":123456789", "\"seed\":[\"9\",0]")
            .replace(
                "\"5\":",
                "\"9\": {\"class_type\":\"PrimitiveInt\",\"inputs\":{\"value\":777}}, \"5\":",
            );
        let m = ComfyMeta::from_prompt_json(&j);
        assert_eq!(m.seed(), Some(777));
    }

    #[test]
    fn unreadable_seed_is_none() {
        for bad in ["-1", "1.5", "\"abc\""] {
            let j = BASIC.replace("123456789", bad);
            assert_eq!(ComfyMeta::from_prompt_json(&j).seed(), None, "{bad}");
        }
    }

    #[test]
    fn conditioning_combine_and_lora() {
        let j = r#"{
          "1": {"class_type":"KSampler","inputs":{"seed":1,"model":["2",0],"positive":["3",0],"negative":["6",0]}},
          "2": {"class_type":"LoraLoader","inputs":{"model":["5",0],"lora_name":"x.safetensors"}},
          "3": {"class_type":"ConditioningCombine","inputs":{"conditioning_1":["4",0],"conditioning_2":["8",0]}},
          "4": {"class_type":"CLIPTextEncode","inputs":{"text":"first"}},
          "8": {"class_type":"CLIPTextEncode","inputs":{"text":"second"}},
          "5": {"class_type":"CheckpointLoaderSimple","inputs":{"ckpt_name":"m.ckpt"}},
          "6": {"class_type":"CLIPTextEncode","inputs":{"text":"neg"}}
        }"#;
        let m = ComfyMeta::from_prompt_json(j);
        assert_eq!(m.prompt(), Some("first"));
        assert_eq!(m.negative(), Some("neg"));
        assert_eq!(m.model(), Some("m.ckpt"));
    }

    #[test]
    fn text_via_link() {
        let j = r#"{
          "1": {"class_type":"KSampler","inputs":{"seed":1,"positive":["2",0],"negative":["3",0]}},
          "2": {"class_type":"CLIPTextEncode","inputs":{"text":["4",0]}},
          "3": {"class_type":"CLIPTextEncode","inputs":{"text":"n"}},
          "4": {"class_type":"PrimitiveString","inputs":{"value":"from primitive"}}
        }"#;
        let m = ComfyMeta::from_prompt_json(j);
        assert_eq!(m.prompt(), Some("from primitive"));
    }

    #[test]
    fn two_ksamplers_hires() {
        let j = r#"{
          "10": {"class_type":"KSampler","inputs":{"seed":200,"positive":["1",0],"negative":["2",0],"model":["3",0]}},
          "9": {"class_type":"KSampler","inputs":{"seed":100,"positive":["1",0],"negative":["2",0],"model":["3",0]}},
          "1": {"class_type":"CLIPTextEncode","inputs":{"text":"p"}},
          "2": {"class_type":"CLIPTextEncode","inputs":{"text":"n"}},
          "3": {"class_type":"CheckpointLoaderSimple","inputs":{"ckpt_name":"m"}}
        }"#;
        let m = ComfyMeta::from_prompt_json(j);
        // ノード id を数として小さい順（"9" が "10" より先）
        assert_eq!(m.seeds, vec![100, 200]);
        assert_eq!(m.prompts, vec!["p"]);
        assert_eq!(m.seed(), Some(100));
    }

    #[test]
    fn cycle_does_not_hang() {
        let j = r#"{
          "1": {"class_type":"KSampler","inputs":{"seed":5,"positive":["2",0],"negative":["2",0],"model":["2",0]}},
          "2": {"class_type":"ConditioningCombine","inputs":{"a":["3",0]}},
          "3": {"class_type":"ConditioningCombine","inputs":{"a":["2",0],"b":["1",0]}}
        }"#;
        let m = ComfyMeta::from_prompt_json(j);
        assert_eq!(m.seed(), Some(5));
        assert_eq!(m.prompt(), None);
        assert_eq!(m.negative(), None);
        assert_eq!(m.model(), None);
    }

    #[test]
    fn deeper_than_limit_is_not_followed() {
        // 20 段つながった先に CLIPTextEncode
        let mut s = String::from(
            r#"{"1":{"class_type":"KSampler","inputs":{"seed":1,"positive":["100",0]}},"#,
        );
        for i in 100..120 {
            s.push_str(&format!(
                r#""{i}":{{"class_type":"ConditioningCombine","inputs":{{"a":["{}",0]}}}},"#,
                i + 1
            ));
        }
        s.push_str(r#""120":{"class_type":"CLIPTextEncode","inputs":{"text":"deep"}}}"#);
        assert_eq!(ComfyMeta::from_prompt_json(&s).prompt(), None);
    }

    #[test]
    fn controlnet_does_not_swap_positive_negative() {
        let j = r#"{
          "1": {"class_type":"KSampler","inputs":{"seed":1,"positive":["2",0],"negative":["2",1]}},
          "2": {"class_type":"ControlNetApplyAdvanced","inputs":{"negative":["4",0],"positive":["3",0]}},
          "3": {"class_type":"CLIPTextEncode","inputs":{"text":"P"}},
          "4": {"class_type":"CLIPTextEncode","inputs":{"text":"N"}}
        }"#;
        let m = ComfyMeta::from_prompt_json(j);
        assert_eq!(m.prompt(), Some("P"));
        assert_eq!(m.negative(), Some("N"));
    }

    #[test]
    fn basic_guider_and_cfg_guider() {
        let j = r#"{
          "1": {"class_type":"SamplerCustomAdvanced","inputs":{"noise":["2",0],"guider":["3",0]}},
          "2": {"class_type":"RandomNoise","inputs":{"noise_seed":99}},
          "3": {"class_type":"BasicGuider","inputs":{"model":["4",0],"conditioning":["5",0]}},
          "4": {"class_type":"UNETLoader","inputs":{"unet_name":"flux.safetensors"}},
          "5": {"class_type":"CLIPTextEncode","inputs":{"text":"flux prompt"}}
        }"#;
        let m = ComfyMeta::from_prompt_json(j);
        assert_eq!(m.seed(), Some(99));
        assert_eq!(m.prompt(), Some("flux prompt"));
        assert_eq!(m.negative(), None);
        assert_eq!(m.model(), Some("flux.safetensors"));
    }

    #[test]
    fn api_node_without_sampler() {
        let j = r#"{"1":{"class_type":"OpenAIGPTImageNodeV2","inputs":{"prompt":"hello","seed":0,"size":"auto"}}}"#;
        let m = ComfyMeta::from_prompt_json(j);
        assert_eq!(m.seed(), Some(0));
        assert_eq!(m.prompt(), Some("hello"));
        assert_eq!(m.negative(), None);
        assert_eq!(m.model(), Some("OpenAIGPTImageNodeV2"));
    }

    #[test]
    fn api_node_with_model_input() {
        let j = r#"{"1":{"class_type":"X","inputs":{"prompt":"p","model":"gpt-image-2"}}}"#;
        assert_eq!(ComfyMeta::from_prompt_json(j).model(), Some("gpt-image-2"));
    }

    #[test]
    fn missing_items_are_none() {
        let j = r#"{"1":{"class_type":"SaveImage","inputs":{"images":["2",0]}}}"#;
        let m = ComfyMeta::from_prompt_json(j);
        assert_eq!(m.seed(), None);
        assert_eq!(m.prompt(), None);
        assert_eq!(m.model(), None);
    }

    #[test]
    fn broken_json_is_empty() {
        for j in ["", "{", "[1,2]", "null", "{\"1\": 5}"] {
            let m = ComfyMeta::from_prompt_json(j);
            assert_eq!(
                (m.seed(), m.prompt(), m.negative(), m.model()),
                (None, None, None, None),
                "{j}"
            );
        }
    }

    #[test]
    fn from_png_in_memory() {
        let png = make(&[
            (Kind::Text, "prompt", BASIC),
            (Kind::Text, "workflow", "{}"),
        ]);
        let dir = std::env::temp_dir().join(format!("mikurabe-comfy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.png");
        std::fs::write(&p, png).unwrap();
        let m = ComfyMeta::read(&p);
        let _ = std::fs::remove_file(&p);
        assert_eq!(m.seed(), Some(123456789));
        assert_eq!(m.source_keys, vec!["prompt", "workflow"]);
    }

    #[test]
    fn png_without_text_is_empty() {
        let m = ComfyMeta::read(Path::new("/nonexistent/none.png"));
        assert_eq!(m, ComfyMeta::default());
    }

    /// 実物（git に入っていない手元ファイル）。無ければ何もしない
    #[test]
    fn real_comfy_cloud_png() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/mockups/01-dark-fullscreen.png");
        if !p.exists() {
            eprintln!("skip: {} が無い", p.display());
            return;
        }
        let m = ComfyMeta::read(&p);
        assert_eq!(m.seed(), Some(0));
        assert!(m.prompt().is_some_and(|s| !s.is_empty()));
        // 入力 `model` が文字列ならそれを使う（無ければ class_type の OpenAIGPTImageNodeV2）
        assert_eq!(m.model(), Some("gpt-image-2"));
        assert!(m.source_keys.contains(&"prompt".to_string()));
    }
}
