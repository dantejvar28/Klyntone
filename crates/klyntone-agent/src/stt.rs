//! Dual-mode Speech-to-Text (STT) engine supporting local `whisper.cpp`
//! (`whisper-cli`) and OpenAI-compatible `/audio/transcriptions` endpoints.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::Deserialize;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use uuid::Uuid;

use crate::backend::acp::resolve_binary;
pub use crate::config::{SttBackendKind, SttConfig};
use crate::credentials::{KeyringBackend, OsKeyringBackend};
use crate::error::{AgentError, AgentResult};

/// Keyring service identifier used for STT API keys.
pub const STT_KEYRING_SERVICE: &str = "klyntone-stt";

/// Default keyring account name used when storing an STT API key.
const STT_KEYRING_USER: &str = "api_key";

/// Target sample rate expected by Whisper and STT endpoints.
pub const TARGET_SAMPLE_RATE: u32 = 16_000;

const WHISPER_BINARY_CANDIDATES: &[&str] = &["whisper-cli", "whisper-cpp", "whisper"];

/// Returns Klyntone's STT models directory (`~/.local/share/klyntone/stt/models/` on Linux).
pub fn stt_models_dir() -> PathBuf {
    ProjectDirs::from("", "", "klyntone")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("klyntone"))
        .join("stt")
        .join("models")
}

/// Resolves the expected filesystem path for a GGML Whisper model (`tiny`, `base`, `small`, etc.).
pub fn whisper_model_path(model_name: &str) -> PathBuf {
    let trimmed = model_name.trim();
    if trimmed.is_empty() {
        return stt_models_dir().join("ggml-base.bin");
    }

    let as_path = Path::new(trimmed);
    if as_path.is_absolute() || trimmed.contains('/') || trimmed.contains('\\') {
        return as_path.to_path_buf();
    }

    let filename = if trimmed.starts_with("ggml-") && trimmed.ends_with(".bin") {
        trimmed.to_string()
    } else {
        format!("ggml-{}.bin", trimmed.to_ascii_lowercase())
    };
    stt_models_dir().join(filename)
}

/// Returns the official HuggingFace `ggerganov/whisper.cpp` GGML download URL for
/// supported built-in models (`tiny`, `base`, `small`).
pub fn whisper_model_download_url(model_name: &str) -> Option<&'static str> {
    match model_name.trim().to_ascii_lowercase().as_str() {
        "tiny" => Some("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin"),
        "base" => Some("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin"),
        "small" => Some("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin"),
        _ => None,
    }
}

/// Detects an executable Whisper CLI binary (`whisper-cli`, `whisper-cpp`, or `whisper`),
/// or validates an explicitly configured binary path.
pub fn detect_whisper_binary(custom_path: Option<&str>) -> Option<PathBuf> {
    if let Some(custom) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        return resolve_binary(custom);
    }

    WHISPER_BINARY_CANDIDATES
        .iter()
        .find_map(|candidate| resolve_binary(candidate))
}

/// Linearly resamples mono `f32` audio from `sample_rate` to 16 kHz.
pub fn resample_to_16khz(samples: &[f32], sample_rate: u32) -> Vec<f32> {
    if samples.is_empty() || sample_rate == 0 {
        return Vec::new();
    }
    if sample_rate == TARGET_SAMPLE_RATE {
        return samples.to_vec();
    }

    let ratio = sample_rate as f64 / TARGET_SAMPLE_RATE as f64;
    let out_len = ((samples.len() as f64) / ratio).round() as usize;
    if out_len == 0 {
        return Vec::new();
    }

    let last_idx = samples.len() - 1;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = (src_pos.floor() as usize).min(last_idx);
        let next_idx = (idx + 1).min(last_idx);
        let frac = (src_pos - idx as f64) as f32;
        let s0 = samples[idx];
        let s1 = samples[next_idx];
        out.push(s0 + (s1 - s0) * frac);
    }
    out
}

/// Encodes mono `f32` samples (`[-1.0, 1.0]`) into a 16-bit PCM WAV byte buffer
/// with a standard 44-byte RIFF/WAVE header.
pub fn encode_wav_i16_mono(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = samples.len().saturating_mul(2);
    let data_size = u32::try_from(data_bytes).unwrap_or(u32::MAX);
    let chunk_size = 36u32.saturating_add(data_size);
    let byte_rate = sample_rate.saturating_mul(2);

    let mut buf = Vec::with_capacity(44 + data_bytes);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&chunk_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // Subchunk1Size (PCM)
    buf.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat (1 = PCM)
    buf.extend_from_slice(&1u16.to_le_bytes()); // NumChannels (1 = mono)
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes()); // BlockAlign (2 bytes)
    buf.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample (16)
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_size.to_le_bytes());

    for &sample in samples {
        let clamped = if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let pcm = (clamped * i16::MAX as f32).round() as i16;
        buf.extend_from_slice(&pcm.to_le_bytes());
    }
    buf
}

/// Builds a `multipart/form-data` request body for OpenAI-compatible
/// `/audio/transcriptions` endpoints, returning `(content_type_header, body)`.
pub fn build_multipart_wav_request(
    wav_bytes: &[u8],
    model: &str,
    language: Option<&str>,
) -> (String, Vec<u8>) {
    let boundary = format!("----klyntone-stt-{}", Uuid::new_v4().simple());
    let content_type = format!("multipart/form-data; boundary={boundary}");

    let clean_model = model.trim().replace(['\r', '\n'], "");
    let clean_lang = language
        .map(|l| l.trim().replace(['\r', '\n'], ""))
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("auto"));

    let mut body = Vec::with_capacity(wav_bytes.len() + 512);

    // `model` field
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(b"Content-Disposition: form-data; name=\"model\"\r\n\r\n");
    body.extend_from_slice(clean_model.as_bytes());
    body.extend_from_slice(b"\r\n");

    // Optional `language` field
    if let Some(lang) = clean_lang {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Disposition: form-data; name=\"language\"\r\n\r\n");
        body.extend_from_slice(lang.as_bytes());
        body.extend_from_slice(b"\r\n");
    }

    // `file` field (`audio.wav`)
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\n",
    );
    body.extend_from_slice(b"Content-Type: audio/wav\r\n\r\n");
    body.extend_from_slice(wav_bytes);
    body.extend_from_slice(b"\r\n");

    // Closing boundary
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    (content_type, body)
}

/// Streams a GGML Whisper model (`tiny`, `base`, or `small`) to a `.part` file
/// inside [`stt_models_dir()`] and renames it atomically upon completion.
pub async fn download_whisper_model(
    model_name: &str,
    on_progress: impl Fn(u64, Option<u64>) + Send + 'static,
) -> AgentResult<PathBuf> {
    let url = whisper_model_download_url(model_name).ok_or_else(|| {
        AgentError::Config(format!(
            "unknown Whisper model '{model_name}'; supported downloadable models are: tiny, base, small"
        ))
    })?;

    let dest_path = whisper_model_path(model_name);
    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let part_path = PathBuf::from(format!("{}.part", dest_path.display()));
    let mut response = reqwest::Client::new().get(url).send().await?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(AgentError::Backend(format!(
            "failed to download Whisper model '{model_name}' from {url} (HTTP {status}): {body}"
        )));
    }

    let total_bytes = response.content_length();
    let mut file = tokio::fs::File::create(&part_path).await?;
    let mut downloaded: u64 = 0;

    let stream_result: AgentResult<()> = async {
        while let Some(chunk) = response.chunk().await? {
            file.write_all(&chunk).await?;
            downloaded = downloaded.saturating_add(chunk.len() as u64);
            on_progress(downloaded, total_bytes);
        }
        file.flush().await?;
        Ok(())
    }
    .await;

    drop(file);
    if let Err(err) = stream_result {
        let _ = tokio::fs::remove_file(&part_path).await;
        return Err(err);
    }

    if let Err(err) = tokio::fs::rename(&part_path, &dest_path).await {
        let _ = tokio::fs::remove_file(&part_path).await;
        return Err(err.into());
    }

    Ok(dest_path)
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Transcribes mono `f32` audio using a local `whisper.cpp` (`whisper-cli`) binary.
pub async fn transcribe_local_whisper(
    samples: &[f32],
    sample_rate: u32,
    config: &SttConfig,
) -> AgentResult<String> {
    if sample_rate == 0 {
        return Err(AgentError::Config(
            "invalid audio sample rate: 0 Hz".to_string(),
        ));
    }
    if samples.is_empty() {
        return Ok(String::new());
    }

    let binary = detect_whisper_binary(config.whisper_binary_path.as_deref()).ok_or_else(|| {
        match config
            .whisper_binary_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(custom) => AgentError::Config(format!(
                "Local Whisper binary not found at configured path '{custom}'. \
                 Verify the path or clear `whisper_binary_path` to auto-detect `whisper-cli`."
            )),
            None => AgentError::Config(
                "Local Whisper binary not found (searched PATH for `whisper-cli`, `whisper-cpp`, and `whisper`). \
                 Install whisper.cpp, set `whisper_binary_path`, or switch STT backend to OpenAI-compatible."
                    .to_string(),
            ),
        }
    })?;

    let model_path = whisper_model_path(&config.whisper_model);
    if !model_path.is_file() {
        return Err(AgentError::Config(format!(
            "Whisper GGML model '{}' is missing at '{}'. \
             Download the model before transcribing (models directory: '{}').",
            config.whisper_model,
            model_path.display(),
            stt_models_dir().display()
        )));
    }

    let resampled = resample_to_16khz(samples, sample_rate);
    let wav_bytes = encode_wav_i16_mono(&resampled, TARGET_SAMPLE_RATE);

    let temp_wav_path = std::env::temp_dir().join(format!("klyntone-stt-{}.wav", Uuid::new_v4()));
    tokio::fs::write(&temp_wav_path, &wav_bytes).await?;
    let _temp_guard = TempFileGuard(temp_wav_path.clone());

    let mut cmd = Command::new(&binary);
    cmd.arg("-m")
        .arg(&model_path)
        .arg("-f")
        .arg(&temp_wav_path)
        .arg("-nt")
        .arg("-np");

    if let Some(lang) = normalize_language(&config.language) {
        cmd.arg("-l").arg(lang);
    }

    let output = cmd.output().await.map_err(|err| {
        AgentError::Backend(format!(
            "failed to invoke Whisper binary '{}': {err}",
            binary.display()
        ))
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AgentError::Backend(format!(
            "Whisper binary '{}' exited with {}: {}",
            binary.display(),
            output.status,
            stderr.trim()
        )));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Resolves the API key for OpenAI-compatible STT requests:
/// 1. `config.api_key_override` (if non-empty)
/// 2. Keyring lookup under service `"klyntone-stt"`
/// 3. `OPENAI_API_KEY` environment variable when `config.api_base_url` points to OpenAI
pub fn resolve_stt_api_key(config: &SttConfig) -> Option<String> {
    resolve_stt_api_key_with(config, &OsKeyringBackend, |name| std::env::var(name).ok())
}

fn resolve_stt_api_key_with<F>(
    config: &SttConfig,
    keyring: &dyn KeyringBackend,
    env_lookup: F,
) -> Option<String>
where
    F: Fn(&str) -> Option<String>,
{
    if let Some(override_key) = config
        .api_key_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(override_key.to_string());
    }

    for account in [STT_KEYRING_USER, config.api_base_url.trim_end_matches('/')] {
        if account.is_empty() {
            continue;
        }
        match keyring.get_secret(STT_KEYRING_SERVICE, account) {
            Ok(Some(secret)) if !secret.trim().is_empty() => {
                return Some(secret.trim().to_string());
            }
            Ok(_) => {}
            Err(err) => {
                tracing::debug!(error = %err, "STT keyring lookup unavailable; continuing fallback");
                break;
            }
        }
    }

    if is_openai_base_url(&config.api_base_url)
        && let Some(env_key) = env_lookup("OPENAI_API_KEY")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    {
        return Some(env_key);
    }

    None
}

fn is_openai_base_url(base_url: &str) -> bool {
    base_url
        .trim()
        .to_ascii_lowercase()
        .contains("api.openai.com")
}

fn normalize_language(language: &str) -> Option<&str> {
    let trimmed = language.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
        None
    } else {
        Some(trimmed)
    }
}

#[derive(Debug, Deserialize)]
struct OpenAiTranscriptionResponse {
    text: String,
}

/// Transcribes mono `f32` audio via an OpenAI-compatible `/audio/transcriptions` endpoint.
pub async fn transcribe_openai_compatible(
    samples: &[f32],
    sample_rate: u32,
    config: &SttConfig,
) -> AgentResult<String> {
    if sample_rate == 0 {
        return Err(AgentError::Config(
            "invalid audio sample rate: 0 Hz".to_string(),
        ));
    }
    if samples.is_empty() {
        return Ok(String::new());
    }

    let base_url = config.api_base_url.trim().trim_end_matches('/');
    if base_url.is_empty() {
        return Err(AgentError::Config(
            "STT API base URL must not be empty".to_string(),
        ));
    }
    let endpoint = format!("{base_url}/audio/transcriptions");

    let api_key = resolve_stt_api_key(config);
    if is_openai_base_url(base_url) && api_key.is_none() {
        return Err(AgentError::AuthRequired {
            provider: "klyntone-stt".to_string(),
            message: "OpenAI STT requires an API key (set `api_key_override`, keyring service `klyntone-stt`, or `OPENAI_API_KEY`)".to_string(),
        });
    }

    let resampled = resample_to_16khz(samples, sample_rate);
    let wav_bytes = encode_wav_i16_mono(&resampled, TARGET_SAMPLE_RATE);

    let model = if config.api_model.trim().is_empty() {
        "whisper-1"
    } else {
        config.api_model.trim()
    };
    let language = normalize_language(&config.language);
    let (content_type, body) = build_multipart_wav_request(&wav_bytes, model, language);

    let mut request = reqwest::Client::new()
        .post(&endpoint)
        .header(reqwest::header::CONTENT_TYPE, content_type)
        .body(body);
    if let Some(key) = api_key {
        request = request.bearer_auth(key);
    }

    let response = request.send().await?;
    let status = response.status();
    if !status.is_success() {
        let err_body = response.text().await.unwrap_or_default();
        return Err(AgentError::Backend(format!(
            "STT API HTTP {status} from {endpoint}: {err_body}"
        )));
    }

    let parsed: OpenAiTranscriptionResponse = response.json().await.map_err(|err| {
        AgentError::Backend(format!("invalid STT API response from {endpoint}: {err}"))
    })?;
    Ok(parsed.text.trim().to_string())
}

/// Unified Speech-to-Text entrypoint dispatching based on `config.backend`.
pub async fn transcribe_audio(
    samples: &[f32],
    sample_rate: u32,
    config: &SttConfig,
) -> AgentResult<String> {
    match config.backend {
        SttBackendKind::LocalWhisper => {
            transcribe_local_whisper(samples, sample_rate, config).await
        }
        SttBackendKind::OpenAiCompatible => {
            transcribe_openai_compatible(samples, sample_rate, config).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AgentConfig;
    use crate::credentials::InMemoryKeyringBackend;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn encode_wav_i16_mono_writes_valid_header_and_pcm_samples() {
        let samples = [0.0f32, 1.0, -1.0, 0.5, -0.5, f32::NAN];
        let wav = encode_wav_i16_mono(&samples, 16_000);

        assert_eq!(wav.len(), 44 + samples.len() * 2);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()),
            36 + (samples.len() as u32) * 2
        );
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u32::from_le_bytes(wav[16..20].try_into().unwrap()), 16);
        assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1); // PCM
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1); // mono
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16_000);
        assert_eq!(u32::from_le_bytes(wav[28..32].try_into().unwrap()), 32_000);
        assert_eq!(u16::from_le_bytes(wav[32..34].try_into().unwrap()), 2);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(
            u32::from_le_bytes(wav[40..44].try_into().unwrap()),
            (samples.len() as u32) * 2
        );

        let pcm: Vec<i16> = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| i16::from_le_bytes(c))
            .collect();
        assert_eq!(pcm[0], 0);
        assert_eq!(pcm[1], i16::MAX);
        assert_eq!(pcm[2], -i16::MAX);
        assert!((pcm[3] - 16384).abs() <= 1);
        assert!((pcm[4] + 16384).abs() <= 1);
        assert_eq!(pcm[5], 0);
    }

    #[test]
    fn resample_to_16khz_converts_48khz_accurately() {
        // 1 second ramp at 48 kHz -> 16,000 samples at 16 kHz.
        let input_len = 48_000usize;
        let input: Vec<f32> = (0..input_len)
            .map(|i| i as f32 / (input_len - 1) as f32)
            .collect();

        let out = resample_to_16khz(&input, 48_000);
        assert_eq!(out.len(), 16_000);
        assert!((out[0] - 0.0).abs() < 1e-6);
        assert!((out[8_000] - (24_000.0 / 47_999.0)).abs() < 1e-4);
        // Every 3rd input sample aligns exactly on the 16 kHz grid.
        for (idx, &val) in out.iter().enumerate() {
            let expected = input[idx * 3];
            assert!(
                (val - expected).abs() < 1e-5,
                "mismatch at output index {idx}: got {val}, expected {expected}"
            );
        }
    }

    #[test]
    fn build_multipart_wav_request_formats_boundaries_fields_and_file() {
        let fake_wav = b"RIFF\x24\x00\x00\x00WAVEfmt ";
        let (content_type, body) = build_multipart_wav_request(fake_wav, "whisper-1", Some("es"));
        let boundary = content_type
            .strip_prefix("multipart/form-data; boundary=")
            .expect("valid multipart content type");

        let body_str = String::from_utf8_lossy(&body);
        assert!(body_str.contains(&format!("--{boundary}\r\n")));
        assert!(
            body_str
                .contains("Content-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n")
        );
        assert!(
            body_str.contains("Content-Disposition: form-data; name=\"language\"\r\n\r\nes\r\n")
        );
        assert!(body_str.contains(
            "Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        ));
        assert!(body.windows(fake_wav.len()).any(|w| w == fake_wav));
        assert!(body_str.ends_with(&format!("--{boundary}--\r\n")));

        // `"auto"` or `None` omits the `language` part.
        let (_, auto_body) = build_multipart_wav_request(fake_wav, "whisper-1", Some("auto"));
        let auto_str = String::from_utf8_lossy(&auto_body);
        assert!(!auto_str.contains("name=\"language\""));
    }

    #[test]
    fn stt_config_defaults_and_serde_backwards_compatibility() {
        let cfg = SttConfig::default();
        assert_eq!(cfg.backend, SttBackendKind::LocalWhisper);
        assert_eq!(cfg.whisper_model, "base");
        assert_eq!(cfg.whisper_binary_path, None);
        assert_eq!(cfg.api_base_url, "https://api.openai.com/v1");
        assert_eq!(cfg.api_model, "whisper-1");
        assert_eq!(cfg.api_key_override, None);
        assert_eq!(cfg.language, "auto");

        // Roundtrip custom SttConfig
        let custom = SttConfig {
            backend: SttBackendKind::OpenAiCompatible,
            whisper_model: "small".to_string(),
            whisper_binary_path: Some("/usr/local/bin/whisper-cli".to_string()),
            api_base_url: "https://api.groq.com/openai/v1".to_string(),
            api_model: "whisper-large-v3-turbo".to_string(),
            api_key_override: Some("gsk_test".to_string()),
            language: "es".to_string(),
        };
        let json = serde_json::to_string(&custom).unwrap();
        let decoded: SttConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, custom);

        // Older AgentConfig JSON without `stt` field deserializes cleanly to defaults.
        let legacy_agent_json = serde_json::json!({
            "providers": [],
            "active_provider_id": "openai",
            "active_model": null,
            "approval_mode": "auto",
            "musical_preset": "general",
            "max_tool_rounds": 16
        });
        let loaded: AgentConfig = serde_json::from_value(legacy_agent_json).unwrap();
        assert_eq!(loaded.stt, SttConfig::default());
    }

    #[tokio::test]
    async fn local_whisper_missing_binary_and_missing_model_errors_are_descriptive() {
        let samples = vec![0.0f32; 1600];

        // Missing binary error
        let missing_bin_cfg = SttConfig {
            whisper_binary_path: Some("/nonexistent/path/to/whisper-cli".to_string()),
            ..SttConfig::default()
        };
        let err = transcribe_local_whisper(&samples, 16_000, &missing_bin_cfg)
            .await
            .unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("binary") && msg.contains("/nonexistent/path/to/whisper-cli"),
            "unexpected missing-binary error: {msg}"
        );

        // Missing model error (create a temporary executable stub so binary detection succeeds)
        let temp_dir = tempfile::tempdir().unwrap();
        let fake_bin = temp_dir.path().join("whisper-cli");
        std::fs::write(&fake_bin, "#!/bin/sh\necho ok\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&fake_bin).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&fake_bin, perms).unwrap();
        }

        let missing_model_cfg = SttConfig {
            whisper_binary_path: Some(fake_bin.display().to_string()),
            whisper_model: "nonexistent-test-model-xyz".to_string(),
            ..SttConfig::default()
        };
        let err = transcribe_local_whisper(&samples, 16_000, &missing_model_cfg)
            .await
            .unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("nonexistent-test-model-xyz") && msg.contains("missing"),
            "unexpected missing-model error: {msg}"
        );
    }

    #[test]
    fn resolve_stt_api_key_prefers_override_then_keyring_then_openai_env() {
        let keyring = InMemoryKeyringBackend::new();
        keyring
            .set_secret(STT_KEYRING_SERVICE, STT_KEYRING_USER, "keyring-secret")
            .unwrap();

        let cfg_override = SttConfig {
            api_key_override: Some("override-secret".to_string()),
            ..SttConfig::default()
        };
        assert_eq!(
            resolve_stt_api_key_with(&cfg_override, &keyring, |_| Some("env-secret".to_string())),
            Some("override-secret".to_string())
        );

        let cfg_keyring = SttConfig::default();
        assert_eq!(
            resolve_stt_api_key_with(&cfg_keyring, &keyring, |_| Some("env-secret".to_string())),
            Some("keyring-secret".to_string())
        );

        let empty_keyring = InMemoryKeyringBackend::new();
        assert_eq!(
            resolve_stt_api_key_with(&cfg_keyring, &empty_keyring, |name| {
                (name == "OPENAI_API_KEY").then(|| "env-secret".to_string())
            }),
            Some("env-secret".to_string())
        );

        let cfg_custom_url = SttConfig {
            api_base_url: "http://127.0.0.1:8000/v1".to_string(),
            ..SttConfig::default()
        };
        assert_eq!(
            resolve_stt_api_key_with(&cfg_custom_url, &empty_keyring, |_| {
                Some("env-secret".to_string())
            }),
            None
        );
    }

    #[tokio::test]
    async fn openai_compatible_posts_multipart_and_parses_text() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 65_536];
            let n = socket.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            assert!(req.starts_with("POST /v1/audio/transcriptions HTTP/1.1"));
            assert!(
                req.to_ascii_lowercase()
                    .contains("authorization: bearer test-key")
            );
            assert!(
                req.to_ascii_lowercase()
                    .contains("multipart/form-data; boundary=")
            );

            let body = r#"{"text":"  hello klyntone  "}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(resp.as_bytes()).await.unwrap();
        });

        let cfg = SttConfig {
            backend: SttBackendKind::OpenAiCompatible,
            api_base_url: format!("http://{addr}/v1"),
            api_model: "whisper-1".to_string(),
            api_key_override: Some("test-key".to_string()),
            language: "en".to_string(),
            ..SttConfig::default()
        };
        let transcript = transcribe_audio(&[0.1, -0.1, 0.2, -0.2], 48_000, &cfg)
            .await
            .unwrap();
        assert_eq!(transcript, "hello klyntone");
        server.await.unwrap();
    }
}
