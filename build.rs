use std::{env, fs, path::Path};

fn collect(root: &Path, dir: &Path, code: &mut String) {
    for entry in fs::read_dir(dir).expect("Build the UI first with npm run build") {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(root, &path, code);
            continue;
        }
        let key = path
            .strip_prefix(root)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        let mime = match path.extension().and_then(|x| x.to_str()) {
            Some("html") => "text/html; charset=utf-8",
            Some("css") => "text/css",
            Some("js") => "text/javascript",
            Some("json") => "application/json",
            _ => "application/octet-stream",
        };
        code.push_str(&format!(
            "{key:?} => Some(({mime:?}, include_bytes!({:?}).as_slice())),\n",
            path
        ));
    }
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_FEATURE_EMBEDDED_UI").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=ui/build");
    let root = env::current_dir().unwrap().join("ui/build");
    assert!(
        root.join("index.html").is_file(),
        "Build ui/ before compiling with embedded-ui"
    );
    let mut code = String::from("match key {\n");
    collect(&root, &root, &mut code);
    code.push_str("_ => None }");
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("assets.rs"),
        code,
    )
    .unwrap();
}
