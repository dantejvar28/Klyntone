//! Resolución de las herramientas externas (`ffmpeg`, `rubberband`).
//!
//! En Linux se toman del `PATH`, como siempre. En Windows el instalador MSI
//! las copia a `<dir del exe>/tools`, así que se prefieren de ahí y se cae al
//! `PATH` cuando no existen (por ejemplo, al correr los tests).

use std::path::PathBuf;

fn bundled(name: &str) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let candidate = exe.parent()?.join("tools").join(name);
    candidate.is_file().then_some(candidate)
}

/// Ruta o nombre con el que invocar `ffmpeg`.
pub fn ffmpeg() -> PathBuf {
    bundled("ffmpeg.exe").unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

/// Ruta o nombre con el que invocar `rubberband`.
pub fn rubberband() -> PathBuf {
    bundled("rubberband.exe").unwrap_or_else(|| PathBuf::from("rubberband"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_the_program_name() {
        // Con o sin `tools/` junto al binario, el nombre siempre es el esperado.
        assert!(
            ffmpeg()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("ffmpeg")
        );
        assert!(
            rubberband()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("rubberband")
        );
    }
}
