use crate::models::{ProviderId, VoiceParams};
use sha2::{Digest, Sha256};

pub fn compute_chunk_cache_key(
    provider: ProviderId,
    model: Option<&str>,
    voice_id: &str,
    params: &VoiceParams,
    chunk_text: &str,
) -> String {
    let mut hasher = Sha256::new();
    let prov = match provider {
        ProviderId::Edge => "edge",
        ProviderId::Gemini => "gemini",
    };
    hasher.update(prov.as_bytes());
    hasher.update(b"\0");
    hasher.update(model.unwrap_or("").as_bytes());
    hasher.update(b"\0");
    hasher.update(voice_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(params.rate.as_deref().unwrap_or("+0%").as_bytes());
    hasher.update(b"\0");
    hasher.update(params.pitch.as_deref().unwrap_or("+0Hz").as_bytes());
    hasher.update(b"\0");
    hasher.update(params.volume.as_deref().unwrap_or("+0%").as_bytes());
    hasher.update(b"\0");
    hasher.update(params.style.as_deref().unwrap_or("").as_bytes());
    hasher.update(b"\0");
    hasher.update(chunk_text.as_bytes());
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_changes_when_voice_or_style_changes() {
        let p1 = VoiceParams::default();
        let p2 = VoiceParams {
            style: Some("warm".into()),
            ..Default::default()
        };
        let k1 = compute_chunk_cache_key(ProviderId::Gemini, Some("m"), "Kore", &p1, "hello");
        let k2 = compute_chunk_cache_key(ProviderId::Gemini, Some("m"), "Kore", &p2, "hello");
        let k3 = compute_chunk_cache_key(ProviderId::Gemini, Some("m"), "Puck", &p1, "hello");
        assert_ne!(k1, k2);
        assert_ne!(k1, k3);
    }
}
