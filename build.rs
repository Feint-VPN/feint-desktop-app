use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/flags");
    let mut flags = String::from("&[\n");
    let mut paths: Vec<_> = fs::read_dir("assets/flags")
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    paths.sort();
    for path in paths {
        if path.extension().is_some_and(|ext| ext == "svg") {
            let code = path.file_stem().unwrap().to_str().unwrap();
            flags.push_str(&format!("({code:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/assets/flags/{code}.svg\")) as &[u8]),\n"));
        }
    }
    flags.push(']');
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("flags.rs"),
        flags,
    )
    .unwrap();
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    // The ICO contains the original 100x100 PNG, without resampling the dots.
    let bytes = include_bytes!("assets/100x100.png");
    let mut icon = vec![0, 0, 1, 0, 1, 0, 100, 100, 0, 0, 1, 0, 32, 0];
    icon.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    icon.extend_from_slice(&22u32.to_le_bytes());
    icon.extend_from_slice(bytes);
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("Feint.ico");
    fs::write(&path, icon).unwrap();
    println!("cargo:rerun-if-changed=assets/100x100.png");
    winresource::WindowsResource::new()
        .set_icon(path.to_str().unwrap())
        .set("ProductName", "Feint")
        .set("FileDescription", "Feint VPN")
        .compile()
        .expect("Windows SDK resource compiler");
}
