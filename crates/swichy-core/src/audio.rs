use crate::error::CoreError;
use crate::models::ExportFormat;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

pub const WAVEFORM_BARS: usize = 48;

#[derive(Debug, Clone)]
pub struct AudioMetrics {
    pub duration_ms: u64,
    pub rms_dbfs: f32,
    pub peak_dbfs: f32,
    pub level_match_gain_db: f32,
    pub peaks: Vec<f32>,
}

/// Normalize Gemini response audio bytes (either RIFF WAV or raw 24 kHz 16-bit mono PCM)
/// into a valid RIFF WAV file buffer.
pub fn normalize_gemini_audio(bytes: &[u8], _mime_type: Option<&str>) -> Result<Vec<u8>, CoreError> {
    if bytes.is_empty() {
        return Err(CoreError::Audio("Gemini returned empty audio bytes.".into()));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        // Check there is actual PCM data beyond the header
        if bytes.len() <= 44 {
            return Err(CoreError::Audio("Gemini returned an empty WAV header.".into()));
        }
        return Ok(bytes.to_vec());
    }

    // Wrap raw 24 kHz mono 16-bit little-endian PCM in a RIFF WAV container
    let sample_count = bytes.len() / 2;
    if sample_count == 0 {
        return Err(CoreError::Audio("Gemini returned zero PCM samples.".into()));
    }

    let mut out = Vec::with_capacity(44 + bytes.len());
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 24_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    {
        let cursor = std::io::Cursor::new(&mut out);
        let mut writer = hound::WavWriter::new(cursor, spec)
            .map_err(|e| CoreError::Audio(format!("Failed to wrap PCM in WAV: {e}")))?;
        for chunk in bytes.chunks_exact(2) {
            let sample = i16::from_le_bytes([chunk[0], chunk[1]]);
            writer
                .write_sample(sample)
                .map_err(|e| CoreError::Audio(format!("WAV sample write error: {e}")))?;
        }
        writer
            .finalize()
            .map_err(|e| CoreError::Audio(format!("WAV finalize error: {e}")))?;
    }
    Ok(out)
}

/// Decode MP3 or WAV file into mono f32 samples (-1.0..=1.0) and sample rate.
pub fn decode_to_mono_f32(path: &Path) -> Result<(Vec<f32>, u32), CoreError> {
    let file = File::open(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| CoreError::Audio(format!("Audio probe failed: {e}")))?;

    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| CoreError::Audio("No audio track found".into()))?;
    let track_id = track.id;
    let sample_rate = track.codec_params.sample_rate.unwrap_or(24_000);

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| CoreError::Audio(format!("Audio codec init failed: {e}")))?;

    let mut mono = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(pkt) => pkt,
            Err(SymphoniaError::IoError(ref e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(SymphoniaError::ResetRequired) => break,
            Err(e) => return Err(CoreError::Audio(format!("Packet read error: {e}"))),
        };

        if packet.track_id() != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(e) => return Err(CoreError::Audio(format!("Decode error: {e}"))),
        };

        let spec = *decoded.spec();
        let channels = spec.channels.count().max(1);
        let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        buf.copy_interleaved_ref(decoded);
        let samples = buf.samples();

        for frame in samples.chunks(channels) {
            let sum: f32 = frame.iter().copied().sum();
            mono.push(sum / channels as f32);
        }
    }

    if mono.is_empty() {
        return Err(CoreError::Audio("Decoded audio contains zero samples".into()));
    }

    Ok((mono, sample_rate))
}

/// Compute duration, RMS dBFS, peak dBFS, preview level-match gain, and 48-bar waveform peaks.
pub fn analyze_audio(path: &Path) -> Result<AudioMetrics, CoreError> {
    let (samples, sample_rate) = decode_to_mono_f32(path)?;
    let duration_ms = ((samples.len() as u128 * 1000) / sample_rate.max(1) as u128) as u64;

    let mut sum_sq = 0.0f64;
    let mut peak = 0.0f32;
    for &s in &samples {
        let abs = s.abs();
        if abs > peak {
            peak = abs;
        }
        sum_sq += (s as f64) * (s as f64);
    }

    let rms = (sum_sq / samples.len() as f64).sqrt() as f32;
    let rms_dbfs = if rms > 1e-6 {
        20.0 * rms.log10()
    } else {
        -60.0
    };
    let peak_dbfs = if peak > 1e-6 {
        20.0 * peak.log10()
    } else {
        -60.0
    };

    let level_match_gain_db = compute_level_match_gain_db(rms_dbfs, peak_dbfs, -18.0);
    let peaks = compute_waveform_peaks(&samples, WAVEFORM_BARS);

    Ok(AudioMetrics {
        duration_ms,
        rms_dbfs,
        peak_dbfs,
        level_match_gain_db,
        peaks,
    })
}

pub fn compute_level_match_gain_db(rms_dbfs: f32, peak_dbfs: f32, target_dbfs: f32) -> f32 {
    if rms_dbfs <= -55.0 {
        return 0.0;
    }
    let desired = (target_dbfs - rms_dbfs).clamp(-12.0, 12.0);
    let max_headroom = (-0.5 - peak_dbfs).max(-12.0);
    desired.min(max_headroom).clamp(-12.0, 12.0)
}

fn compute_waveform_peaks(samples: &[f32], bars: usize) -> Vec<f32> {
    if samples.is_empty() || bars == 0 {
        return vec![0.1; bars];
    }
    let chunk_size = (samples.len() / bars).max(1);
    let mut raw_peaks = Vec::with_capacity(bars);
    let mut global_max = 0.0f32;

    for i in 0..bars {
        let start = i * chunk_size;
        if start >= samples.len() {
            raw_peaks.push(0.05);
            continue;
        }
        let end = ((i + 1) * chunk_size).min(samples.len());
        let p = samples[start..end]
            .iter()
            .map(|s| s.abs())
            .fold(0.0f32, f32::max);
        if p > global_max {
            global_max = p;
        }
        raw_peaks.push(p);
    }

    let norm = if global_max > 1e-5 { global_max } else { 1.0 };
    raw_peaks
        .into_iter()
        .map(|p| (p / norm).clamp(0.08, 1.0))
        .collect()
}

/// Concatenate multiple chunk files of the same format into one candidate audio file.
pub fn concat_chunks(
    chunk_paths: &[std::path::PathBuf],
    format: ExportFormat,
    output_path: &Path,
) -> Result<(), CoreError> {
    if chunk_paths.is_empty() {
        return Err(CoreError::Audio("No chunks to concatenate".into()));
    }
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    if chunk_paths.len() == 1 {
        std::fs::copy(&chunk_paths[0], output_path)?;
        return Ok(());
    }

    let tmp_path = output_path.with_extension("tmp");
    match format {
        ExportFormat::Wav => {
            let mut all_samples: Vec<i16> = Vec::new();
            let mut spec = None;
            for p in chunk_paths {
                let mut reader = hound::WavReader::open(p)
                    .map_err(|e| CoreError::Audio(format!("WAV chunk read error: {e}")))?;
                if spec.is_none() {
                    spec = Some(reader.spec());
                }
                for s in reader.samples::<i16>() {
                    all_samples.push(
                        s.map_err(|e| CoreError::Audio(format!("WAV sample decode error: {e}")))?,
                    );
                }
            }
            let spec = spec.ok_or_else(|| CoreError::Audio("Missing WAV spec".into()))?;
            let mut writer = hound::WavWriter::create(&tmp_path, spec)
                .map_err(|e| CoreError::Audio(format!("WAV output create error: {e}")))?;
            for s in all_samples {
                writer
                    .write_sample(s)
                    .map_err(|e| CoreError::Audio(format!("WAV write error: {e}")))?;
            }
            writer
                .finalize()
                .map_err(|e| CoreError::Audio(format!("WAV finalize error: {e}")))?;
        }
        ExportFormat::Mp3 => {
            let mut out = File::create(&tmp_path)?;
            for (idx, p) in chunk_paths.iter().enumerate() {
                let bytes = std::fs::read(p)?;
                let slice = if idx == 0 {
                    &bytes[..]
                } else {
                    strip_id3v2_prefix(&bytes)
                };
                out.write_all(slice)?;
            }
            out.flush()?;
        }
    }
    std::fs::rename(&tmp_path, output_path)?;
    Ok(())
}

fn strip_id3v2_prefix(bytes: &[u8]) -> &[u8] {
    if bytes.len() >= 10 && &bytes[0..3] == b"ID3" {
        let size = ((bytes[6] as usize & 0x7f) << 21)
            | ((bytes[7] as usize & 0x7f) << 14)
            | ((bytes[8] as usize & 0x7f) << 7)
            | (bytes[9] as usize & 0x7f);
        let total = 10 + size;
        if total < bytes.len() {
            return &bytes[total..];
        }
    }
    bytes
}

/// Export a candidate audio file to MP3 or WAV atomically, never overwriting unless `overwrite` is true.
pub fn export_audio(
    source_path: &Path,
    target_path: &Path,
    target_format: ExportFormat,
    overwrite: bool,
) -> Result<(), CoreError> {
    if !source_path.exists() {
        return Err(CoreError::NotFound(format!(
            "Source audio missing: {}",
            source_path.display()
        )));
    }
    if target_path.exists() && !overwrite {
        return Err(CoreError::FileExists(target_path.display().to_string()));
    }
    if let Some(parent) = target_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let source_ext = source_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let tmp_path = target_path.with_extension("swichy.tmp");

    match (source_ext.as_str(), target_format) {
        ("mp3", ExportFormat::Mp3) | ("wav", ExportFormat::Wav) => {
            std::fs::copy(source_path, &tmp_path)?;
        }
        (_, ExportFormat::Wav) => {
            let (samples, sample_rate) = decode_to_mono_f32(source_path)?;
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let mut writer = hound::WavWriter::create(&tmp_path, spec)
                .map_err(|e| CoreError::Audio(format!("WAV export create error: {e}")))?;
            for s in samples {
                let pcm = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                writer
                    .write_sample(pcm)
                    .map_err(|e| CoreError::Audio(format!("WAV export write error: {e}")))?;
            }
            writer
                .finalize()
                .map_err(|e| CoreError::Audio(format!("WAV export finalize error: {e}")))?;
        }
        (_, ExportFormat::Mp3) => {
            let (samples, sample_rate) = decode_to_mono_f32(source_path)?;
            let pcm_i16: Vec<i16> = samples
                .into_iter()
                .map(|s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
                .collect();
            let mp3_bytes = encode_mono_i16_to_mp3(&pcm_i16, sample_rate)?;
            std::fs::write(&tmp_path, mp3_bytes)?;
        }
    }

    std::fs::rename(&tmp_path, target_path)?;
    Ok(())
}

fn encode_mono_i16_to_mp3(samples: &[i16], sample_rate: u32) -> Result<Vec<u8>, CoreError> {
    let mut encoder =
        oxideav_mp3::Mp3Encoder::new(128, sample_rate, oxideav_mp3::ChannelMode::SingleChannel)
            .map_err(|e| CoreError::Audio(format!("MP3 encoder init failed: {e:?}")))?;
    encoder
        .push_samples(samples)
        .map_err(|e| CoreError::Audio(format!("MP3 encode failed: {e:?}")))?;
    let mut out = Vec::new();
    encoder
        .finish(&mut out)
        .map_err(|e| CoreError::Audio(format!("MP3 flush failed: {e:?}")))?;
    Ok(out)
}
