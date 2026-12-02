use crate::models::Language;
use unicode_segmentation::UnicodeSegmentation;

pub const DEFAULT_EDGE_MAX_CHARS: usize = 1800;
pub const DEFAULT_GEMINI_MAX_CHARS: usize = 1500;

fn is_khmer_letter(c: char) -> bool {
    let u = c as u32;
    // Khmer consonants & independent vowels & dependent vowels/signs (excluding punctuation/digits)
    matches!(u, 0x1780..=0x17D3) || matches!(u, 0x17DC..=0x17DD)
}

fn is_khmer_block(c: char) -> bool {
    let u = c as u32;
    matches!(u, 0x1780..=0x17FF | 0x19E0..=0x19FF)
}

fn is_latin_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || (c.is_alphabetic() && !is_khmer_block(c))
}

fn is_khmer_sentence_mark(c: char) -> bool {
    matches!(c, '។' | '៕' | '៚')
}

fn is_latin_sentence_mark(c: char) -> bool {
    matches!(c, '.' | '!' | '?')
}

/// Detect whether text is Khmer, English, or Mixed.
pub fn detect_script(text: &str) -> Language {
    let mut khmer_count = 0usize;
    let mut latin_count = 0usize;

    for c in text.chars() {
        if is_khmer_letter(c) {
            khmer_count += 1;
        } else if is_latin_letter(c) {
            latin_count += 1;
        }
    }

    if khmer_count == 0 && latin_count == 0 {
        return Language::English;
    }
    if khmer_count > 0 && latin_count == 0 {
        return Language::Khmer;
    }
    if latin_count > 0 && khmer_count == 0 {
        return Language::English;
    }

    let total = khmer_count + latin_count;
    let minority = khmer_count.min(latin_count);
    if minority >= 2 && (minority * 100 / total) >= 10 {
        Language::Mixed
    } else if khmer_count >= latin_count {
        Language::Khmer
    } else {
        Language::English
    }
}

/// Trim only outer whitespace and reject empty, punctuation-only, or emoji-only input.
pub fn validate_input(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter some text to generate speech.".to_string());
    }
    let has_speakable = trimmed
        .chars()
        .any(|c| c.is_alphanumeric() || is_khmer_block(c) && !is_khmer_sentence_mark(c));
    if !has_speakable {
        return Err("Add words or numbers—punctuation and emoji alone cannot be spoken.".to_string());
    }
    Ok(trimmed.to_string())
}

/// Split text into chunks at sentence boundaries, never breaking an extended grapheme cluster.
/// Preserves interior text unchanged unless `strip_zwsp` is true.
pub fn chunk_text(raw: &str, max_chars: usize, strip_zwsp: bool) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let working = if strip_zwsp {
        trimmed.replace('\u{200B}', "")
    } else {
        trimmed.to_string()
    };

    let limit = max_chars.max(40);
    let sentences = split_sentences_preserving_graphemes(&working);
    let mut chunks = Vec::new();
    let mut current = String::new();

    for sentence in sentences {
        let s = sentence.trim();
        if s.is_empty() {
            continue;
        }
        let s_len = s.chars().count();
        if s_len > limit {
            if !current.is_empty() {
                chunks.push(current.trim().to_string());
                current.clear();
            }
            for piece in split_oversized_sentence(s, limit) {
                chunks.push(piece);
            }
            continue;
        }

        let cur_len = current.chars().count();
        let sep_len = if current.is_empty() { 0 } else { 1 };
        if cur_len + sep_len + s_len <= limit {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(s);
        } else {
            if !current.is_empty() {
                chunks.push(current.trim().to_string());
            }
            current = s.to_string();
        }
    }

    if !current.trim().is_empty() {
        chunks.push(current.trim().to_string());
    }

    chunks
}

fn split_sentences_preserving_graphemes(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();

    for g in text.graphemes(true) {
        buf.push_str(g);
        let ends_sentence = g.chars().any(|c| {
            is_khmer_sentence_mark(c) || is_latin_sentence_mark(c) || c == '\n'
        });
        if ends_sentence {
            let trimmed = buf.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
            buf.clear();
        }
    }

    if !buf.trim().is_empty() {
        out.push(buf.trim().to_string());
    }
    out
}

fn split_oversized_sentence(sentence: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut buf_chars = 0usize;

    // Prefer splitting at whitespace or ZWSP if available; otherwise split on grapheme cluster boundaries.
    let mut last_break_byte: Option<usize> = None;

    for g in sentence.graphemes(true) {
        let g_chars = g.chars().count();
        if buf_chars + g_chars > limit && !buf.is_empty() {
            if let Some(break_idx) = last_break_byte {
                let head = buf[..break_idx].trim().to_string();
                let tail = buf[break_idx..].trim_start().to_string();
                if !head.is_empty() {
                    out.push(head);
                }
                buf = tail;
                buf_chars = buf.chars().count();
                last_break_byte = None;
            } else {
                out.push(buf.trim().to_string());
                buf.clear();
                buf_chars = 0;
            }
        }
        buf.push_str(g);
        buf_chars += g_chars;
        if g == " " || g == "\t" || g == "\u{200B}" || g == "," || g == "、" {
            last_break_byte = Some(buf.len());
        }
    }

    if !buf.trim().is_empty() {
        out.push(buf.trim().to_string());
    }
    out
}

/// Propose a safe cross-platform filename from the first few words.
pub fn propose_export_filename(text: &str) -> String {
    let cleaned: String = text
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\n' | '\r' | '\t' => ' ',
            c if c.is_control() => ' ',
            other => other,
        })
        .collect();

    let words: Vec<&str> = cleaned.split_whitespace().take(6).collect();
    let mut base = words.join("_");
    // Limit length to keep paths comfortable on Windows
    if base.chars().count() > 48 {
        base = base.chars().take(48).collect();
    }
    let base = base.trim_matches(|c: char| c == '.' || c == '_' || c == ' ');
    if base.is_empty() {
        "swichy_audio".to_string()
    } else {
        base.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_khmer_english_and_mixed() {
        assert_eq!(detect_script("សួស្តីកម្ពុជា។"), Language::Khmer);
        assert_eq!(detect_script("Hello and welcome."), Language::English);
        assert_eq!(
            detect_script("សួស្តី welcome to Phnom Penh ថ្ងៃនេះ។"),
            Language::Mixed
        );
    }

    #[test]
    fn rejects_empty_punctuation_and_emoji_only() {
        assert!(validate_input("   \n\t ").is_err());
        assert!(validate_input("... ។ ៕ !!").is_err());
        assert!(validate_input("😀🎉✨").is_err());
        assert_eq!(validate_input("  សួស្តី!  ").unwrap(), "សួស្តី!");
    }

    #[test]
    fn chunker_splits_khmer_sentences_and_never_breaks_consonant_stacks() {
        // "ខ្ញុំ" (k + coeng + nh + u + m) has a subscript consonant stack
        let text = "ខ្ញុំសុខសប្បាយណាស់ថ្ងៃនេះ។ ថ្ងៃនេះអាកាសធាតុល្អណាស់សម្រាប់ការដើរលេង៕";
        let chunks = chunk_text(text, 40, false);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0], "ខ្ញុំសុខសប្បាយណាស់ថ្ងៃនេះ។");
        assert_eq!(chunks[1], "ថ្ងៃនេះអាកាសធាតុល្អណាស់សម្រាប់ការដើរលេង៕");

        // Force split inside a stacked word string to confirm grapheme integrity (no orphan coeng U+17D2 at end/start)
        let stacked = "ខ្ញុំ".repeat(25);
        let forced = chunk_text(&stacked, 40, false);
        assert!(forced.len() >= 2);
        for piece in forced {
            assert!(!piece.starts_with('\u{17D2}'));
            assert!(!piece.ends_with('\u{17D2}'));
        }
    }

    #[test]
    fn preserves_zwsp_by_default_and_strips_when_enabled() {
        let with_zwsp = "សួស្តី\u{200B}កម្ពុជា។";
        assert_eq!(chunk_text(with_zwsp, 200, false)[0], with_zwsp);
        assert_eq!(chunk_text(with_zwsp, 200, true)[0], "សួស្តីកម្ពុជា។");
    }
}
