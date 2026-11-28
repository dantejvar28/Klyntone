//! Curated catalog of open-source plugins and orchestral sample libraries.
//!
//! The catalog never bundles third-party binaries. Packages are installed
//! through the system package manager (`pkexec pacman` on Arch) and orchestras
//! are downloaded to the user data directory by `scripts/install_orchestra.sh`.

use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogCategory {
    Instrument,
    Effect,
    Drums,
    Orchestra,
}

impl CatalogCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Instrument => "Instrumento",
            Self::Effect => "Efecto",
            Self::Drums => "Batería",
            Self::Orchestra => "Orquesta",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogFilter {
    All,
    Instruments,
    Effects,
    Drums,
    Orchestra,
    Lv2,
    Installed,
}

impl CatalogFilter {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Instruments,
        Self::Effects,
        Self::Drums,
        Self::Orchestra,
        Self::Lv2,
        Self::Installed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Todos",
            Self::Instruments => "Instrumentos",
            Self::Effects => "Efectos",
            Self::Drums => "Baterías",
            Self::Orchestra => "Orquesta",
            Self::Lv2 => "LV2",
            Self::Installed => "Instalados",
        }
    }

    pub fn matches(self, entry: &CatalogEntry, installed: bool) -> bool {
        match self {
            Self::All => true,
            Self::Instruments => entry.category == CatalogCategory::Instrument,
            Self::Effects => entry.category == CatalogCategory::Effect,
            Self::Drums => entry.category == CatalogCategory::Drums,
            Self::Orchestra => entry.category == CatalogCategory::Orchestra,
            Self::Lv2 => entry.format.contains("LV2"),
            Self::Installed => installed,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CatalogEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub vendor: &'static str,
    pub category: CatalogCategory,
    pub format: &'static str,
    pub license: &'static str,
    pub description: &'static str,
    pub package: Option<&'static str>,
    pub url: Option<&'static str>,
    pub match_names: &'static [&'static str],
    pub size: &'static str,
    pub orchestra: bool,
}

pub const ENTRIES: &[CatalogEntry] = &[
    CatalogEntry {
        id: "surge-xt",
        name: "Surge XT",
        vendor: "Surge Synth Team",
        category: CatalogCategory::Instrument,
        format: "VST3 · CLAP · LV2",
        license: "GPL-3.0",
        description: "Sintetizador híbrido con más de 2700 presets, FM, wavetable y modelado físico.",
        package: Some("surge-xt-vst3"),
        url: Some("https://surge-synthesizer.github.io/"),
        match_names: &["surge xt"],
        size: "~180 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "dexed",
        name: "Dexed",
        vendor: "asb2m10",
        category: CatalogCategory::Instrument,
        format: "VST3",
        license: "GPL-3.0",
        description: "Emulación FM del Yamaha DX7, compatible con cartuchos SysEx.",
        package: Some("dexed-vst3"),
        url: Some("https://asb2m10.github.io/dexed/"),
        match_names: &["dexed"],
        size: "~10 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "ob-xf",
        name: "OB-Xf",
        vendor: "Surge Synth Team",
        category: CatalogCategory::Instrument,
        format: "VST3",
        license: "GPL-3.0",
        description: "Sintetizador analógico virtual basado en Oberheim OB-X, OB-Xa y OB-8.",
        package: Some("ob-xf-vst3"),
        url: Some("https://github.com/surge-synthesizer/OB-Xf"),
        match_names: &["ob-xf", "ob xf"],
        size: "~20 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "odin2",
        name: "Odin 2",
        vendor: "The Audio Programmer",
        category: CatalogCategory::Instrument,
        format: "VST3 · LV2",
        license: "GPL-3.0",
        description: "Sintetizador polifónico de 24 voces con modulación y efectos.",
        package: Some("odin2-synthesizer-vst3"),
        url: Some("https://github.com/TheWaveWarden/odin2"),
        match_names: &["odin2", "odin 2"],
        size: "~90 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "cardinal",
        name: "Cardinal",
        vendor: "DISTRHO",
        category: CatalogCategory::Instrument,
        format: "VST3 · LV2",
        license: "GPL-3.0",
        description: "Sintetizador modular con cientos de módulos open source.",
        package: Some("cardinal-vst3"),
        url: Some("https://github.com/DISTRHO/Cardinal"),
        match_names: &["cardinal"],
        size: "~250 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "sfizz",
        name: "sfizz",
        vendor: "sfztools",
        category: CatalogCategory::Instrument,
        format: "VST3 · LV2",
        license: "BSD-2-Clause",
        description: "Sampler SFZ (VST3, LV2 y Pd). Es el motor recomendado para las librerías de orquesta.",
        package: Some("sfizz-ui"),
        url: Some("https://sfz.tools/sfizz/"),
        match_names: &["sfizz"],
        size: "~8 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "drumgizmo",
        name: "DrumGizmo",
        vendor: "DrumGizmo",
        category: CatalogCategory::Drums,
        format: "LV2",
        license: "GPL-3.0",
        description: "Sampler de batería multicapa con kits open source.",
        package: Some("drumgizmo-lv2"),
        url: Some("https://drumgizmo.org/"),
        match_names: &["drumgizmo"],
        size: "~20 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "geonkick",
        name: "Geonkick",
        vendor: "Geonkick",
        category: CatalogCategory::Drums,
        format: "VST3 · LV2",
        license: "GPL-3.0",
        description: "Sintetizador de percusión con envelopes y filtros.",
        package: Some("geonkick-vst3"),
        url: Some("https://github.com/Geonkick/geonkick"),
        match_names: &["geonkick"],
        size: "~5 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "lsp-plugins",
        name: "LSP Plugins",
        vendor: "LSP",
        category: CatalogCategory::Effect,
        format: "VST3 · LV2",
        license: "LGPL-3.0",
        description: "Suite de EQ, compresores, dinámica, medidores y mastering.",
        package: Some("lsp-plugins-vst3"),
        url: Some("https://lsp-plug.in/"),
        match_names: &["lsp"],
        size: "~100 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "dragonfly-reverb",
        name: "Dragonfly Reverb",
        vendor: "Michael Willis",
        category: CatalogCategory::Effect,
        format: "VST3 · LV2",
        license: "GPL-3.0",
        description: "Reverbs de sala, hall y plate de alta calidad.",
        package: Some("dragonfly-reverb-vst3"),
        url: Some("https://michaelwillis.github.io/dragonfly-reverb/"),
        match_names: &["dragonfly"],
        size: "~30 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "zam-plugins",
        name: "Zam Plugins",
        vendor: "ZamAudio",
        category: CatalogCategory::Effect,
        format: "VST3 · LV2",
        license: "GPL-2.0+",
        description: "EQ, compresor, limiter, delay y utilidades de mezcla.",
        package: Some("zam-plugins-vst3"),
        url: Some("https://www.zamaudio.com/"),
        match_names: &["zam"],
        size: "~60 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "aida-x",
        name: "AIDA-X",
        vendor: "AIDA DSP",
        category: CatalogCategory::Effect,
        format: "VST3 · LV2",
        license: "GPL-3.0",
        description: "Reproductor de modelos de amplificadores y cajas.",
        package: Some("aida-x-vst3"),
        url: Some("https://github.com/AidaDSP/AIDA-X"),
        match_names: &["aida"],
        size: "~20 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "master-me",
        name: "Master Me",
        vendor: "Master Me",
        category: CatalogCategory::Effect,
        format: "VST3",
        license: "GPL-3.0",
        description: "Mastering automático para streaming, podcasts y radio.",
        package: Some("master_me-vst3"),
        url: Some("https://github.com/trummerschlunk/master_me"),
        match_names: &["master me", "master_me"],
        size: "~5 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "calf",
        name: "Calf Studio Gear",
        vendor: "Calf",
        category: CatalogCategory::Effect,
        format: "LV2",
        license: "LGPL/GPL",
        description: "Suite clásica de efectos de Linux: compresor, reverb, EQ y más.",
        package: Some("calf"),
        url: Some("https://calf-studio-gear.org/"),
        match_names: &["calf"],
        size: "~30 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "x42",
        name: "x42 Plugins",
        vendor: "Robin Gareus",
        category: CatalogCategory::Effect,
        format: "LV2",
        license: "GPL-2.0+",
        description: "Medidores, filtros, delay y utilidades profesionales.",
        package: Some("x42-plugins-lv2"),
        url: Some("https://x42-plugins.com/x42/"),
        match_names: &["x42"],
        size: "~10 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "distrho-ports",
        name: "DISTRHO Ports",
        vendor: "DISTRHO",
        category: CatalogCategory::Effect,
        format: "VST3 · LV2",
        license: "GPL",
        description: "Colección de efectos y sintetizadores portados a Linux.",
        package: Some("distrho-ports-vst3"),
        url: Some("https://github.com/DISTRHO/DISTRHO-Ports"),
        match_names: &["distrho"],
        size: "~80 MB",
        orchestra: false,
    },
    CatalogEntry {
        id: "vsco2",
        name: "VSCO 2 Community Edition",
        vendor: "Versilian Studios",
        category: CatalogCategory::Orchestra,
        format: "SFZ · sfizz",
        license: "CC0-1.0",
        description: "Orquesta de cámara completa: cuerdas, maderas, metales y percusión.",
        package: None,
        url: Some("https://versilian-studios.com/vsco-community/"),
        match_names: &["vsco"],
        size: "2.3 GB",
        orchestra: true,
    },
    CatalogEntry {
        id: "sonatina",
        name: "Sonatina Symphonic Orchestra",
        vendor: "Mattias Westlund / Peter Eastman",
        category: CatalogCategory::Orchestra,
        format: "SFZ · sfizz",
        license: "CC Sampling Plus 1.0",
        description: "Librería orquestal clásica en SFZ, con artículaciones y secciones.",
        package: None,
        url: Some("https://github.com/peastman/sso"),
        match_names: &["sonatina"],
        size: "1.39 GB",
        orchestra: true,
    },
    CatalogEntry {
        id: "vpo",
        name: "Virtual Playing Orchestra",
        vendor: "Paul Battersby",
        category: CatalogCategory::Orchestra,
        format: "SFZ · sfizz",
        license: "Licencias mixtas / atribución",
        description: "Orquesta completa derivada de VSCO 2, Sonatina y otras fuentes libres.",
        package: None,
        url: Some("https://virtualplaying.com/virtual-playing-orchestra/"),
        match_names: &["virtual playing"],
        size: "618 MB",
        orchestra: true,
    },
    CatalogEntry {
        id: "vcsl",
        name: "VCSL (Versilian Community Sample Library)",
        vendor: "Versilian Studios",
        category: CatalogCategory::Orchestra,
        format: "SFZ · sfizz",
        license: "CC0-1.0",
        description: "Biblioteca general de dominio público con orquesta, percusión e instrumentos del mundo.",
        package: None,
        url: Some("https://versilian-studios.com/vcsl/"),
        match_names: &["vcsl"],
        size: "~5 GB",
        orchestra: true,
    },
    CatalogEntry {
        id: "nbo",
        name: "No Budget Orchestra",
        vendor: "Mihai Sorohan",
        category: CatalogCategory::Orchestra,
        format: "SFZ · sfizz",
        license: "CC BY-SA 4.0",
        description: "Orquesta completa en SFZ con cuerdas, maderas, metales y percusión sinfónica.",
        package: None,
        url: Some("https://github.com/ssj71/No-Budget-Orchestra"),
        match_names: &["no budget"],
        size: "~615 MB",
        orchestra: true,
    },
];

/// Orchestra libraries that need an SFZ sampler (sfizz) to be played.
pub const ORCHESTRA_LIBRARY_IDS: [&str; 5] = ["vsco2", "sonatina", "vpo", "nbo", "vcsl"];

/// Arch packages that ship the sfizz plugins. `sfizz-ui` pulls the VST3, LV2
/// and Pd builds in one step.
pub const SFIZZ_PACKAGES: [&str; 3] = ["sfizz-ui", "sfizz-vst3", "sfizz-lv2"];

/// Usual install locations of the sfizz VST3/LV2 plugins.
pub fn sfizz_plugin_paths() -> Vec<PathBuf> {
    let mut paths = vec![
        PathBuf::from("/usr/lib/vst3/sfizz.vst3"),
        PathBuf::from("/usr/local/lib/vst3/sfizz.vst3"),
        PathBuf::from("/usr/lib/lv2/sfizz.lv2"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        paths.push(home.join(".vst3/sfizz.vst3"));
        paths.push(home.join(".lv2/sfizz.lv2"));
    }
    paths
}

/// Pure sfizz probe: `package_installed` comes from the package manager and
/// `exists` checks every candidate plugin path. Tests inject both.
pub fn sfizz_detected_with(
    package_installed: bool,
    candidates: &[PathBuf],
    exists: &dyn Fn(&std::path::Path) -> bool,
) -> bool {
    package_installed || candidates.iter().any(|path| exists(path))
}

/// Detects sfizz through pacman or its plugin files on disk.
pub fn sfizz_detected() -> bool {
    let package_installed = SFIZZ_PACKAGES.iter().any(|package| {
        Command::new("pacman")
            .args(["-Qq", package])
            .output()
            .is_ok_and(|output| output.status.success())
    });
    sfizz_detected_with(package_installed, &sfizz_plugin_paths(), &|path| {
        path.exists()
    })
}

/// True when at least one orchestra library is installed but sfizz is not:
/// without a sampler the SFZ files cannot be played.
pub fn should_warn_missing_sampler(orchestra_ids: &[&str], sfizz_present: bool) -> bool {
    !sfizz_present
        && orchestra_ids
            .iter()
            .any(|id| ORCHESTRA_LIBRARY_IDS.contains(id))
}

pub fn orchestra_root() -> PathBuf {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    data.join("klyntone").join("orchestra")
}

pub fn orchestra_dir(id: &str) -> PathBuf {
    orchestra_root().join(id)
}

pub fn is_orchestra_installed(id: &str) -> bool {
    orchestra_dir(id).is_dir()
}

pub fn install_packages(packages: &[String]) -> Result<String, String> {
    if packages.is_empty() {
        return Err("no hay paquetes para instalar".to_string());
    }
    let mut command = Command::new("pkexec");
    command
        .arg("pacman")
        .arg("-S")
        .arg("--needed")
        .arg("--noconfirm")
        .args(packages);
    match command.output() {
        Ok(output) if output.status.success() => Ok(format!("Instalados: {}", packages.join(", "))),
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(format!(
                "pacman falló. Podés ejecutar manualmente: sudo pacman -S --needed {}\n{}",
                packages.join(" "),
                stderr.trim()
            ))
        }
        Err(error) => Err(format!(
            "No se pudo ejecutar pkexec ({error}). Ejecutá manualmente: sudo pacman -S --needed {}",
            packages.join(" ")
        )),
    }
}

pub fn install_orchestra(script: &str, id: &str) -> Result<String, String> {
    let path = std::env::temp_dir().join(format!("klyntone-install-orchestra-{id}.sh"));
    std::fs::write(&path, script)
        .map_err(|error| format!("no se pudo preparar el instalador: {error}"))?;
    let output = Command::new("sh")
        .arg(&path)
        .arg(id)
        .output()
        .map_err(|error| format!("no se pudo ejecutar el instalador: {error}"))?;
    let _ = std::fs::remove_file(&path);
    if output.status.success() {
        Ok(format!(
            "Librería orquestal instalada en {}",
            orchestra_dir(id).display()
        ))
    } else {
        Err(format!(
            "La descarga falló:\n{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

pub fn pacman_command(packages: &[String]) -> String {
    format!(
        "sudo pacman -S --needed {}",
        packages
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pacman_command_lists_packages() {
        let command = pacman_command(&["surge-xt-vst3".to_string(), "calf".to_string()]);
        assert!(command.contains("pacman -S --needed"));
        assert!(command.contains("surge-xt-vst3"));
        assert!(command.contains("calf"));
    }

    #[test]
    fn catalog_filters_match_categories_and_formats() {
        let entry = ENTRIES
            .iter()
            .find(|entry| entry.id == "calf")
            .expect("calf entry");
        assert!(CatalogFilter::Effects.matches(entry, false));
        assert!(CatalogFilter::Lv2.matches(entry, false));
        assert!(!CatalogFilter::Instruments.matches(entry, false));
        assert!(CatalogFilter::Installed.matches(entry, true));
        assert!(!CatalogFilter::Installed.matches(entry, false));
    }

    #[test]
    fn orchestra_paths_are_under_klyntone_directory() {
        let root = orchestra_root();
        assert!(root.ends_with("klyntone/orchestra"));
        assert!(orchestra_dir("vsco2").ends_with("klyntone/orchestra/vsco2"));
    }

    #[test]
    fn sfizz_entry_installs_the_arch_ui_package() {
        let entry = ENTRIES
            .iter()
            .find(|entry| entry.id == "sfizz")
            .expect("sfizz entry");
        assert_eq!(entry.package, Some("sfizz-ui"));
    }

    #[test]
    fn orchestra_entries_include_vcsl_and_nbo() {
        let vcsl = ENTRIES
            .iter()
            .find(|entry| entry.id == "vcsl")
            .expect("vcsl entry");
        assert_eq!(vcsl.license, "CC0-1.0");
        assert_eq!(vcsl.format, "SFZ · sfizz");
        assert_eq!(vcsl.url, Some("https://versilian-studios.com/vcsl/"));
        assert!(vcsl.orchestra);

        let nbo = ENTRIES
            .iter()
            .find(|entry| entry.id == "nbo")
            .expect("nbo entry");
        assert_eq!(nbo.license, "CC BY-SA 4.0");
        assert_eq!(nbo.format, "SFZ · sfizz");
        assert_eq!(
            nbo.url,
            Some("https://github.com/ssj71/No-Budget-Orchestra")
        );
        assert!(nbo.orchestra);
    }

    #[test]
    fn every_orchestra_entry_needs_the_sampler() {
        for entry in ENTRIES.iter().filter(|entry| entry.orchestra) {
            assert!(
                ORCHESTRA_LIBRARY_IDS.contains(&entry.id),
                "{} is missing from ORCHESTRA_LIBRARY_IDS",
                entry.id
            );
        }
    }

    #[test]
    fn missing_sampler_warning_requires_orchestra_and_no_sfizz() {
        assert!(should_warn_missing_sampler(&["vsco2"], false));
        assert!(should_warn_missing_sampler(&["nbo", "vcsl"], false));
        assert!(!should_warn_missing_sampler(&["vsco2"], true));
        assert!(!should_warn_missing_sampler(&[], false));
        assert!(!should_warn_missing_sampler(&["surge-xt", "calf"], false));
    }

    #[test]
    fn sfizz_detection_accepts_package_or_plugin_file() {
        let candidate = PathBuf::from("/usr/lib/vst3/sfizz.vst3");
        let found = sfizz_detected_with(true, &[], &|_| false);
        let plugin = sfizz_detected_with(false, std::slice::from_ref(&candidate), &|path| {
            path.ends_with("sfizz.vst3")
        });
        let missing = sfizz_detected_with(false, &[candidate], &|_| false);

        assert!(found);
        assert!(plugin);
        assert!(!missing);
    }
}
