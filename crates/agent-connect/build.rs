//! Embeds the console (`ui/build`, produced by `npm --prefix ui run build`) into the binary.
//!
//! Without a built console the binary still builds and serves a page explaining how to build
//! it. Set `AGENT_CONNECT_REQUIRE_UI=1` (release builds do) to fail instead, and
//! `AGENT_CONNECT_UI_DIR` to embed a build from somewhere else.

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-env-changed=AGENT_CONNECT_UI_DIR");
    println!("cargo:rerun-if-env-changed=AGENT_CONNECT_REQUIRE_UI");
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = env::var_os("AGENT_CONNECT_UI_DIR").map_or_else(|| manifest.join("../../ui/build"), PathBuf::from);
    // Watch the parent, which always exists: cargo reruns a build script on every build while a
    // watched path is missing.
    println!("cargo:rerun-if-changed={}", dir.parent().unwrap_or(&dir).display());
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut files = Vec::new();
    if dir.join("200.html").is_file() {
        collect(&dir, &dir, &mut files);
        files.sort();
    } else if env::var_os("AGENT_CONNECT_REQUIRE_UI").is_some_and(|v| v == "1") {
        panic!(
            "AGENT_CONNECT_REQUIRE_UI=1 but {} has no built console; run `npm --prefix ui ci && npm --prefix ui run build`",
            dir.display()
        );
    }

    let mut out = String::from("/// Embedded console files: path relative to the build directory, and contents.\n");
    out.push_str("pub static ASSETS: &[(&str, &[u8])] = &[\n");
    for (rel, abs) in &files {
        out.push_str(&format!("    ({rel:?}, include_bytes!({:?})),\n", abs.display().to_string()));
    }
    out.push_str("];\n");
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("ui_assets.rs"), out).unwrap();
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            println!("cargo:rerun-if-changed={}", path.display());
            collect(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            let rel = rel.to_string_lossy().replace('\\', "/");
            if rel != "README.md" {
                out.push((rel, path.canonicalize().unwrap_or(path)));
            }
        }
    }
}
