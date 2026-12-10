use std::fs;
use std::path::{Path, PathBuf};

use klyntone_core::PluginFormat;
use klyntone_plugin::{
    PluginPaths, PluginScanner, current_platform, lv2_supported, scan_one, vst2_extension,
    vst3_arch_dir, vst3_library_extension,
};
use tempfile::TempDir;

const PLATFORM: klyntone_plugin::Platform = current_platform();
const VST2_EXT: &str = vst2_extension(PLATFORM);
const LV2_SUPPORTED: bool = lv2_supported(PLATFORM);

fn write_file(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, b"not a real plugin").unwrap();
}

fn vst2_file(root: &Path, name: &str) -> PathBuf {
    let path = root.join(format!("{name}.{VST2_EXT}"));
    write_file(&path);
    path
}

fn make_vst3(root: &Path, name: &str) -> PathBuf {
    let bundle = root.join(format!("{name}.vst3"));
    write_file(
        &bundle
            .join("Contents")
            .join(vst3_arch_dir(PLATFORM))
            .join(format!("{name}.{}", vst3_library_extension(PLATFORM))),
    );
    bundle
}

fn scanner_for(
    vst2: Vec<PathBuf>,
    vst3: Vec<PathBuf>,
    clap: Vec<PathBuf>,
    lv2: Vec<PathBuf>,
) -> PluginScanner {
    PluginScanner::with_paths(PluginPaths {
        vst2,
        vst3,
        clap,
        lv2,
    })
}

fn find<'a>(
    plugins: &'a [klyntone_plugin::PluginInfo],
    name: &str,
) -> &'a klyntone_plugin::PluginInfo {
    plugins
        .iter()
        .find(|plugin| plugin.name == name)
        .unwrap_or_else(|| panic!("plugin `{name}` was not discovered"))
}

#[test]
fn discovers_supported_formats_with_metadata() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();

    let vst2 = root.join("vst2");
    let legacy_path = vst2_file(&vst2, "LegacyComp");
    write_file(&vst2.join("README.txt"));
    fs::create_dir_all(vst2.join("NotAPlugin")).unwrap();

    let vst3 = root.join("vst3");
    make_vst3(&vst3, "SuperSynth");
    make_vst3(&vst3, "Reverb");
    // A bundle without a library for this platform is not usable.
    fs::create_dir_all(vst3.join("Broken.vst3")).unwrap();

    let clap = root.join("clap");
    write_file(&clap.join("Fancy.clap"));
    write_file(&clap.join("notes.txt"));

    let lv2 = root.join("lv2");
    fs::create_dir_all(lv2.join("Room.lv2")).unwrap();
    write_file(&lv2.join("Room.lv2").join(format!("room.{VST2_EXT}")));

    let scanner = scanner_for(
        vec![vst2.clone()],
        vec![vst3.clone()],
        vec![clap.clone()],
        vec![lv2.clone()],
    );
    let plugins = scanner.scan();

    let expected = if LV2_SUPPORTED { 5 } else { 4 };
    assert_eq!(plugins.len(), expected);
    assert!(!plugins.iter().any(|plugin| plugin.name == "Broken"));
    assert!(!plugins.iter().any(|plugin| plugin.name == "README"));

    let legacy = find(&plugins, "LegacyComp");
    assert_eq!(legacy.format, PluginFormat::Vst2);
    assert_eq!(legacy.vendor, None);
    assert!(legacy.has_editor);
    assert!(!legacy.is_instrument);
    assert_eq!(legacy.path, fs::canonicalize(&legacy_path).unwrap());
    assert_eq!(legacy.id, legacy.path.to_string_lossy());

    let synth = find(&plugins, "SuperSynth");
    assert_eq!(synth.format, PluginFormat::Vst3);
    assert_eq!(synth.vendor, None);
    assert!(synth.has_editor);
    assert!(synth.is_instrument);
    assert_eq!(
        synth.path,
        fs::canonicalize(vst3.join("SuperSynth.vst3")).unwrap()
    );
    assert_eq!(synth.id, synth.path.to_string_lossy());

    let reverb = find(&plugins, "Reverb");
    assert_eq!(reverb.format, PluginFormat::Vst3);
    assert!(!reverb.is_instrument);
    assert!(reverb.has_editor);

    let fancy = find(&plugins, "Fancy");
    assert_eq!(fancy.format, PluginFormat::Clap);
    assert_eq!(fancy.vendor, None);
    assert!(!fancy.has_editor);
    assert!(!fancy.is_instrument);
    assert_eq!(
        fancy.path,
        fs::canonicalize(clap.join("Fancy.clap")).unwrap()
    );

    if LV2_SUPPORTED {
        let room = find(&plugins, "Room");
        assert_eq!(room.format, PluginFormat::Lv2);
        assert_eq!(room.vendor, None);
        assert!(!room.has_editor);
        assert!(!room.is_instrument);
        assert_eq!(room.path, fs::canonicalize(lv2.join("Room.lv2")).unwrap());
    } else {
        assert!(
            !plugins
                .iter()
                .any(|plugin| plugin.format == PluginFormat::Lv2),
            "LV2 must stay hidden on this target"
        );
    }
}

#[test]
fn sorts_plugin_names_case_insensitively() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();

    let vst2 = root.join("vst2");
    vst2_file(&vst2, "zeta");
    vst2_file(&vst2, "Alpha");

    let vst3 = root.join("vst3");
    make_vst3(&vst3, "Delta");

    let clap = root.join("clap");
    write_file(&clap.join("beta.clap"));

    let lv2 = root.join("lv2");
    fs::create_dir_all(lv2.join("Gamma.lv2")).unwrap();
    write_file(&lv2.join("Gamma.lv2").join(format!("gamma.{VST2_EXT}")));

    let scanner = scanner_for(vec![vst2], vec![vst3], vec![clap], vec![lv2]);
    let plugins = scanner.scan();

    let names: Vec<&str> = plugins.iter().map(|plugin| plugin.name.as_str()).collect();
    let mut expected = vec!["Alpha", "beta", "Delta", "zeta"];
    if LV2_SUPPORTED {
        expected.insert(3, "Gamma");
    }
    assert_eq!(names, expected);
}

#[test]
#[cfg(unix)]
fn deduplicates_plugins_reachable_from_multiple_roots() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();

    let vst2 = root.join("vst2");
    write_file(&vst2.join("Alpha.so"));

    let clap = root.join("clap");
    write_file(&clap.join("Fancy.clap"));

    // A symlinked alias of a plugin root must not produce duplicates.
    let alias = root.join("vst2-alias");
    std::os::unix::fs::symlink(&vst2, &alias).unwrap();

    let scanner = scanner_for(
        vec![vst2.clone(), alias, vst2],
        Vec::new(),
        vec![clap.clone(), clap],
        Vec::new(),
    );
    let plugins = scanner.scan();

    assert_eq!(plugins.len(), 2);
    assert_eq!(
        plugins
            .iter()
            .filter(|plugin| plugin.name == "Alpha")
            .count(),
        1
    );
    assert_eq!(
        plugins
            .iter()
            .filter(|plugin| plugin.name == "Fancy")
            .count(),
        1
    );

    let mut ids: Vec<&str> = plugins.iter().map(|plugin| plugin.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), plugins.len());
}

#[test]
fn fracture_bundle_is_classified_as_an_instrument() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let vst3 = root.join("vst3");
    make_vst3(&vst3, "Klyntone Fracture");

    let scanner = scanner_for(Vec::new(), vec![vst3], Vec::new(), Vec::new());
    let plugins = scanner.scan();

    let fracture = find(&plugins, "Klyntone Fracture");
    assert_eq!(fracture.format, PluginFormat::Vst3);
    assert!(
        fracture.is_instrument,
        "Klyntone Fracture must be discovered as an instrument, not an effect"
    );
}

#[test]
#[cfg(unix)]
fn does_not_follow_symlink_loops() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();
    let vst2 = root.join("vst2");
    write_file(&vst2.join("Alpha.so"));
    std::os::unix::fs::symlink(&vst2, vst2.join("loop")).unwrap();

    let scanner = scanner_for(vec![vst2], Vec::new(), Vec::new(), Vec::new());
    let plugins = scanner.scan();

    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].name, "Alpha");
}

#[test]
fn scan_one_recognizes_each_supported_path() {
    let temp = TempDir::new().unwrap();
    let root = temp.path();

    let vst2 = vst2_file(root, "Legacy");
    let vst2_info = scan_one(&vst2).expect("VST2 library should be recognized");
    assert_eq!(vst2_info.format, PluginFormat::Vst2);
    assert_eq!(vst2_info.name, "Legacy");

    let vst3 = make_vst3(root, "Synth");
    let vst3_info = scan_one(&vst3).expect("VST3 bundle should be recognized");
    assert_eq!(vst3_info.format, PluginFormat::Vst3);
    assert_eq!(vst3_info.name, "Synth");
    assert!(vst3_info.is_instrument);

    let clap = root.join("Tool.clap");
    write_file(&clap);
    let clap_info = scan_one(&clap).expect("CLAP file should be recognized");
    assert_eq!(clap_info.format, PluginFormat::Clap);
    assert_eq!(clap_info.name, "Tool");

    if LV2_SUPPORTED {
        let lv2 = root.join("Space.lv2");
        fs::create_dir_all(&lv2).unwrap();
        write_file(&lv2.join(format!("space.{VST2_EXT}")));
        let lv2_info = scan_one(&lv2).expect("LV2 bundle should be recognized");
        assert_eq!(lv2_info.format, PluginFormat::Lv2);
        assert_eq!(lv2_info.name, "Space");
    }

    let text = root.join("readme.txt");
    write_file(&text);
    assert!(scan_one(&text).is_none());

    let broken = root.join("Broken.vst3");
    fs::create_dir_all(&broken).unwrap();
    assert!(scan_one(&broken).is_none());
}
