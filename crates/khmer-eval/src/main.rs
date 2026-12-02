use serde::Deserialize;
use std::path::PathBuf;
use std::time::Instant;
use swichy_core::models::VoiceParams;
use swichy_core::providers::edge::{EdgeProvider, EdgeRunnerConfig};
use swichy_core::providers::gemini::{GeminiProvider, DEFAULT_GEMINI_MODEL};
use swichy_core::providers::{SynthesizeChunkRequest, TtsProvider};
use swichy_core::text::{chunk_text, detect_script, DEFAULT_EDGE_MAX_CHARS, DEFAULT_GEMINI_MAX_CHARS};

#[derive(Deserialize)]
struct EvalSentence {
    id: String,
    category: String,
    text: String,
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let sentences_path = repo_root.join("tools/khmer-eval/sentences.json");
    let out_dir = repo_root.join("tools/khmer-eval/output");
    std::fs::create_dir_all(&out_dir).expect("create output dir");

    let raw = std::fs::read_to_string(&sentences_path).expect("read sentences.json");
    let sentences: Vec<EvalSentence> = serde_json::from_str(&raw).expect("parse sentences.json");

    let run_live = args.iter().any(|a| a == "--live");
    let gemini_key = std::env::var("GEMINI_API_KEY").ok();

    let edge = EdgeProvider::new(EdgeRunnerConfig::auto_detect(Some(&repo_root)));
    let gemini = GeminiProvider::default_production();

    let mut rows_html = String::new();
    for s in &sentences {
        let script = detect_script(&s.text);
        let edge_chunks = chunk_text(&s.text, DEFAULT_EDGE_MAX_CHARS, false);
        let gemini_chunks = chunk_text(&s.text, DEFAULT_GEMINI_MAX_CHARS, false);
        let chars = s.text.chars().count();
        let bytes = s.text.len();

        let mut edge_cell = format!("{} chunk(s)", edge_chunks.len());
        let mut gemini_cell = format!("{} chunk(s) (not run)", gemini_chunks.len());

        if run_live {
            let t0 = Instant::now();
            let edge_out = out_dir.join(format!("{}_edge_sreymom.mp3", s.id));
            match edge
                .synthesize_chunk(&SynthesizeChunkRequest {
                    text: s.text.clone(),
                    voice_id: "km-KH-SreymomNeural".into(),
                    model: None,
                    params: VoiceParams::default(),
                    output_path: edge_out.clone(),
                    api_key: None,
                })
                .await
            {
                Ok(_) => {
                    edge_cell = format!(
                        "<audio controls src=\"{}_edge_sreymom.mp3\"></audio><br><small>{} ms</small>",
                        s.id,
                        t0.elapsed().as_millis()
                    );
                }
                Err(e) => {
                    edge_cell = format!("ERR: {}", e.message);
                }
            }

            if let Some(ref key) = gemini_key {
                let t1 = Instant::now();
                let gem_out = out_dir.join(format!("{}_gemini_kore.wav", s.id));
                match gemini
                    .synthesize_chunk(&SynthesizeChunkRequest {
                        text: s.text.clone(),
                        voice_id: "Kore".into(),
                        model: Some(DEFAULT_GEMINI_MODEL.into()),
                        params: VoiceParams::default(),
                        output_path: gem_out,
                        api_key: Some(key.clone()),
                    })
                    .await
                {
                    Ok(_) => {
                        gemini_cell = format!(
                            "<audio controls src=\"{}_gemini_kore.wav\"></audio><br><small>{} ms</small>",
                            s.id,
                            t1.elapsed().as_millis()
                        );
                    }
                    Err(e) => {
                        gemini_cell = format!("ERR: {}", e.message);
                    }
                }
            }
        }

        rows_html.push_str(&format!(
            "<tr><td>{}<br><small>{}</small></td><td lang=\"km\" style=\"font-size:1.05rem;line-height:1.8\">{}</td><td>{:?}<br>{} chars / {} B</td><td>{}</td><td>{}</td><td><select><option>-</option><option>1 Poor</option><option>2 Fair</option><option>3 Good</option><option>4 Natural</option><option>5 Native</option></select></td></tr>\n",
            s.id, s.category, s.text, script, chars, bytes, edge_cell, gemini_cell
        ));
    }

    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>SWICHY Khmer Listening Eval</title><style>body{{font-family:system-ui,sans-serif;max-width:1200px;margin:2rem auto;padding:0 1rem}}table{{width:100%;border-collapse:collapse}}th,td{{border:1px solid #d4d4d8;padding:0.65rem;vertical-align:top;text-align:left}}th{{background:#f4f4f5}}</style></head><body><h1>SWICHY TTS — 20-Sentence Khmer Listening Evaluation</h1><p>Run with <code>cargo run -p khmer-eval -- --live</code> (and optional <code>GEMINI_API_KEY=...</code>) to generate live audio clips.</p><table><thead><tr><th>ID</th><th>Khmer Text</th><th>Metrics</th><th>Edge (Sreymom)</th><th>Gemini (Kore)</th><th>Native Score</th></tr></thead><tbody>{rows_html}</tbody></table></body></html>"
    );
    let report_path = out_dir.join("report.html");
    std::fs::write(&report_path, html).expect("write report.html");
    println!("Wrote Khmer eval report to {}", report_path.display());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentences_corpus_has_20_valid_entries() {
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        let raw = std::fs::read_to_string(repo_root.join("tools/khmer-eval/sentences.json")).unwrap();
        let items: Vec<EvalSentence> = serde_json::from_str(&raw).unwrap();
        assert_eq!(items.len(), 20);
        for item in items {
            assert!(!item.text.trim().is_empty());
        }
    }
}
