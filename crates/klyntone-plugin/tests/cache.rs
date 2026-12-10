use std::fs;
use std::path::PathBuf;

use klyntone_core::PluginFormat;
use klyntone_plugin::{
    PluginCache, PluginInfo, PluginPaths, PluginScanner, current_platform, vst2_extension,
};
use tempfile::TempDir;

fn example_plugin(name: &str) -> PluginInfo {
    PluginInfo {
        id: format!("/plugins/{name}.clap"),
        name: name.to_string(),
        vendor: Some("Klyntone Tests".to_string()),
        format: PluginFormat::Clap,
        path: PathBuf::from(format!("/plugins/{name}.clap")),
        is_instrument: false,
        has_editor: true,
    }
}

#[test]
fn cache_round_trips_metadata() {
    let temp = TempDir::new().unwrap();
    let path = temp
        .path()
        .join("nested")
        .join("cache")
        .join("plugins.json");
    let cache = PluginCache::with_path(&path);

    assert_eq!(cache.path(), path.as_path());
    assert!(cache.load().is_none(), "missing cache should load as None");

    let plugins = vec![
        example_plugin("Alpha"),
        example_plugin("Beta"),
        example_plugin("Gamma"),
    ];
    cache.save(&plugins).unwrap();

    assert!(path.is_file());
    let loaded = cache.load().expect("cache should load after saving");
    assert_eq!(loaded, plugins);
}

#[test]
fn corrupt_cache_loads_as_none_and_can_be_replaced() {
    let temp = TempDir::new().unwrap();
    let path = temp.path().join("plugins.json");
    fs::write(&path, b"{ this is not valid json").unwrap();

    let cache = PluginCache::with_path(&path);
    assert!(cache.load().is_none());

    let plugins = vec![example_plugin("Recovered")];
    cache.save(&plugins).unwrap();
    assert_eq!(cache.load().unwrap(), plugins);
}

#[test]
fn scan_and_cache_persists_scanner_results() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();

    let vst2 = root.join("vst2");
    fs::create_dir_all(&vst2).unwrap();
    let extension = vst2_extension(current_platform());
    fs::write(vst2.join(format!("Alpha.{extension}")), b"fake").unwrap();
    fs::write(vst2.join(format!("Beta.{extension}")), b"fake").unwrap();

    let clap = root.join("clap");
    fs::create_dir_all(&clap).unwrap();
    fs::write(clap.join("Fancy.clap"), b"fake").unwrap();

    let scanner = PluginScanner::with_paths(PluginPaths {
        vst2: vec![vst2],
        vst3: Vec::new(),
        clap: vec![clap],
        lv2: Vec::new(),
    });

    let cache = PluginCache::with_path(root.join("cache").join("plugins.json"));
    let plugins = cache.scan_and_cache(&scanner).unwrap();

    assert_eq!(plugins.len(), 3);
    assert_eq!(
        plugins
            .iter()
            .map(|plugin| plugin.name.as_str())
            .collect::<Vec<_>>(),
        ["Alpha", "Beta", "Fancy"]
    );
    assert_eq!(cache.load().unwrap(), plugins);
}

#[test]
fn load_or_scan_prefers_valid_cached_data() {
    let temp = TempDir::new().unwrap();
    let cache = PluginCache::with_path(temp.path().join("plugins.json"));

    let cached = vec![example_plugin("FromCache")];
    cache.save(&cached).unwrap();

    let scanner = PluginScanner::with_paths(PluginPaths::default());
    assert_eq!(cache.load_or_scan(&scanner), cached);
}

#[test]
fn default_cache_path_uses_klyntone_cache_directory() {
    if let Some(path) = PluginCache::cache_path() {
        assert_eq!(
            path.file_name(),
            Some(std::ffi::OsStr::new("plugins-v3.json"))
        );
        // `directories` usa sufijos distintos por OS (`~/.cache/klyntone` en
        // Linux, `AppData\Local\klyntone\cache` en Windows), así que solo se
        // exige que el directorio de la aplicación esté en la ruta.
        assert!(
            path.components()
                .any(|component| component.as_os_str() == "klyntone"),
            "unexpected cache path: {}",
            path.display()
        );
    }
}
