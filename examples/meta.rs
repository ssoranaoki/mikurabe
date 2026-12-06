//! 確かめ用: `cargo run --example meta -- a.png b.png` で、読んだ結果を JSON で出す。

#[allow(dead_code)]
#[path = "../src/comfy.rs"]
mod comfy;
#[allow(dead_code)]
#[path = "../src/meta.rs"]
mod meta;

use serde_json::json;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("使い方: cargo run --example meta -- a.png [b.png ...]");
        std::process::exit(2);
    }
    for a in &args {
        let m = comfy::ComfyMeta::read(std::path::Path::new(a));
        let v = json!({
            "file": a,
            "seed": m.seed(),
            "seeds": m.seeds,
            "prompt": m.prompt(),
            "negative_prompt": m.negative(),
            "model": m.model(),
            "source_keys": m.source_keys,
            "other_counts": {
                "prompts": m.prompts.len(),
                "negatives": m.negatives.len(),
                "models": m.models.len(),
            },
        });
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
    }
}
