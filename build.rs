use std::{env,path::PathBuf};
#[path = "build/atlas_pack.rs"]
mod atlas_pack;
#[path = "build/app_icon.rs"]
mod app_icon;

fn main() {
    println!("cargo:rerun-if-changed=build/atlas_pack.rs");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=build/app_icon.rs");
    println!("cargo:rerun-if-changed=assets/lingqi-poses.png");
    println!("cargo:rerun-if-env-changed=RC");
    app_icon::write(&output);
    for name in ["adjacent-turn-face", "adjacent-turn-body", "center-head-transitions",
        "low-turn-back", "direct-down-body", "half-side-transitions",
        "grounded-middle-transitions", "standing-turn-back", "adjacent-turn-eyes", "center-head-eyes"] {
        let input = format!("assets/{name}.png");
        println!("cargo:rerun-if-changed={input}");
        let bytes = atlas_pack::pack_png(&std::fs::read(&input).expect("read animation atlas"))
            .unwrap_or_else(|e| panic!("{input}: {e}"));
        std::fs::write(output.join(format!("{name}.lqa")), bytes).expect("write packed animation atlas");
    }
    println!("cargo:rerun-if-changed=windows/app.manifest");
    if env::var("CARGO_CFG_TARGET_OS").as_deref()!=Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref()!=Ok("msvc") {
        return;
    }
    let manifest=PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("windows/app.manifest");
    app_icon::compile(&output);
    // Embed the application's explicit standard-user execution level in
    // EVERY build. Do not leave elevation up to legacy installer detection.
    println!("cargo:rustc-link-arg-bin=lingqi=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bin=lingqi=/MANIFESTUAC:NO");
    println!("cargo:rustc-link-arg-bin=lingqi=/MANIFESTINPUT:{}",manifest.display());
}
