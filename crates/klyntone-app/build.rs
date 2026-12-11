//! Amplía la pila del hilo principal en Windows (MSVC).
//!
//! El hilo de UI ejecuta eframe y, dentro de sus callbacks de ventana, el
//! render de los editores de plugins. Algunos plugins (p. ej. Klyntone
//! Fracture, vía un `HashMap::reserve_rehash` con marco de ~1,01 MB) piden más
//! de la reserva por defecto de 1 MB y abortan con 0xC000041D al redimensionar
//! el editor.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        println!("cargo:rustc-link-arg-bins=/STACK:16777216");
    }
}
