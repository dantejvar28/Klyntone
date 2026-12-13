//! Sidecar files for opaque plugin state.
//!
//! A state file is self-describing so corrupted or truncated files are rejected
//! before the bytes reach a plugin:
//!
//! ```text
//! magic[8] | version u16 | reserved u16 | payload_len u32 | checksum u32 | payload
//! ```
//!
//! The checksum is FNV-1a 32-bit over the payload. Files are written to a
//! temporary sibling and renamed into place so a crash cannot leave a partially
//! written state file under the final name.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use klyntone_core::PluginSlotId;

const MAGIC: &[u8; 8] = b"KLYNSTAT";
const VERSION: u16 = 1;
const HEADER_LEN: usize = MAGIC.len() + 2 + 2 + 4 + 4;

/// Maximum accepted payload size (64 MiB).
pub const MAX_STATE_BYTES: usize = 64 * 1024 * 1024;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// File name used for a slot's state sidecar next to the project file.
pub fn state_file_name(slot_id: PluginSlotId) -> String {
    format!("plugin-state-{slot_id}.bin")
}

/// Writes `payload` to `path` atomically.
pub fn save_state_file(path: &Path, payload: &[u8]) -> Result<(), String> {
    if payload.len() > MAX_STATE_BYTES {
        return Err(format!(
            "el estado del plugin supera el límite de {MAX_STATE_BYTES} bytes"
        ));
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "no se pudo crear el directorio de estado {}: {error}",
                parent.display()
            )
        })?;
    }

    let file_name = path
        .file_name()
        .ok_or_else(|| format!("ruta de estado inválida: {}", path.display()))?;
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(
        ".{}.{}.{counter}.tmp",
        file_name.to_string_lossy(),
        std::process::id()
    ));

    let mut header = Vec::with_capacity(HEADER_LEN);
    header.extend_from_slice(MAGIC);
    header.extend_from_slice(&VERSION.to_le_bytes());
    header.extend_from_slice(&0u16.to_le_bytes());
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| "el estado del plugin es demasiado grande".to_string())?;
    header.extend_from_slice(&payload_len.to_le_bytes());
    header.extend_from_slice(&checksum(payload).to_le_bytes());

    let write_result = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(&header)?;
        file.write_all(payload)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "no se pudo escribir el estado {}: {error}",
            tmp.display()
        ));
    }
    if let Err(error) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "no se pudo reemplazar el estado {}: {error}",
            path.display()
        ));
    }
    Ok(())
}

/// Reads and validates a state file written by [`save_state_file`].
pub fn load_state_file(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("no se pudo leer el estado {}: {error}", path.display()))?;
    let max_file_len = (HEADER_LEN + MAX_STATE_BYTES) as u64;
    if metadata.len() > max_file_len {
        return Err(format!(
            "el estado {} supera el límite de {MAX_STATE_BYTES} bytes",
            path.display()
        ));
    }
    let data = fs::read(path)
        .map_err(|error| format!("no se pudo leer el estado {}: {error}", path.display()))?;
    if data.len() < HEADER_LEN {
        return Err(format!("el estado {} está truncado", path.display()));
    }
    if &data[..MAGIC.len()] != MAGIC {
        return Err(format!(
            "el estado {} tiene un magic inválido",
            path.display()
        ));
    }
    let version = u16::from_le_bytes(
        data[MAGIC.len()..MAGIC.len() + 2]
            .try_into()
            .map_err(|_| "cabecera de estado truncada".to_string())?,
    );
    if version != VERSION {
        return Err(format!(
            "versión de estado no soportada: {version} (esperada {VERSION})"
        ));
    }
    let length_offset = MAGIC.len() + 2 + 2;
    let payload_len = u32::from_le_bytes(
        data[length_offset..length_offset + 4]
            .try_into()
            .map_err(|_| "cabecera de estado truncada".to_string())?,
    ) as usize;
    if payload_len > MAX_STATE_BYTES {
        return Err(format!(
            "el estado {} supera el límite de {MAX_STATE_BYTES} bytes",
            path.display()
        ));
    }
    let checksum_offset = length_offset + 4;
    let expected_checksum = u32::from_le_bytes(
        data[checksum_offset..checksum_offset + 4]
            .try_into()
            .map_err(|_| "cabecera de estado truncada".to_string())?,
    );
    let expected_len = HEADER_LEN
        .checked_add(payload_len)
        .ok_or_else(|| "longitud de estado fuera de rango".to_string())?;
    if data.len() < expected_len {
        return Err(format!("el estado {} está truncado", path.display()));
    }
    if data.len() > expected_len {
        return Err(format!(
            "el estado {} contiene datos sobrantes",
            path.display()
        ));
    }
    let payload = &data[HEADER_LEN..];
    let actual_checksum = checksum(payload);
    if actual_checksum != expected_checksum {
        return Err(format!(
            "checksum inválido en {}: {actual_checksum:08x} != {expected_checksum:08x}",
            path.display()
        ));
    }
    Ok(payload.to_vec())
}

fn checksum(data: &[u8]) -> u32 {
    let mut hash = 0x811c_9dc5u32;
    for byte in data {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("klyntone-plugin-state-{}", PluginSlotId::new()));
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }

        fn join(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn state_file_name_is_slot_specific() {
        let slot = PluginSlotId::new();
        let name = state_file_name(slot);
        assert!(name.contains(&slot.to_string()));
        assert_ne!(name, state_file_name(PluginSlotId::new()));
    }

    #[test]
    fn roundtrip_preserves_payload() {
        let dir = TempDir::new();
        let path = dir.join("state.bin");
        let payload = b"opaque plugin state".to_vec();
        save_state_file(&path, &payload).expect("save state");
        assert_eq!(load_state_file(&path).expect("load state"), payload);
    }

    #[test]
    fn truncated_file_is_rejected() {
        let dir = TempDir::new();
        let path = dir.join("state.bin");
        save_state_file(&path, b"1234567890").expect("save state");
        let data = fs::read(&path).expect("read state");
        fs::write(&path, &data[..data.len() - 1]).expect("truncate state");
        let error = load_state_file(&path).expect_err("truncated state must fail");
        assert!(error.contains("truncado"), "unexpected error: {error}");
    }

    #[test]
    fn invalid_magic_is_rejected() {
        let dir = TempDir::new();
        let path = dir.join("state.bin");
        save_state_file(&path, b"payload").expect("save state");
        let mut data = fs::read(&path).expect("read state");
        data[0] ^= 0xff;
        fs::write(&path, data).expect("write corrupted state");
        let error = load_state_file(&path).expect_err("bad magic must fail");
        assert!(
            error.contains("magic inválido"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn invalid_checksum_is_rejected() {
        let dir = TempDir::new();
        let path = dir.join("state.bin");
        save_state_file(&path, b"payload").expect("save state");
        let mut data = fs::read(&path).expect("read state");
        let last = data.len() - 1;
        data[last] ^= 0xff;
        fs::write(&path, data).expect("write corrupted state");
        let error = load_state_file(&path).expect_err("bad checksum must fail");
        assert!(
            error.contains("checksum inválido"),
            "unexpected error: {error}"
        );
    }
}
