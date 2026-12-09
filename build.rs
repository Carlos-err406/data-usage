use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/title_image.m");
    println!("cargo:rerun-if-changed=src/throttle_editor.m");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => panic!("unsupported macOS architecture: {other}"),
    };
    let mut objects = Vec::new();
    for name in ["title_image", "throttle_editor"] {
        let object = out.join(format!("{name}.o"));
        assert!(
            Command::new("xcrun")
                .args([
                    "clang",
                    "-arch",
                    arch,
                    "-fobjc-arc",
                    "-O2",
                    "-Wall",
                    "-Werror",
                    "-c"
                ])
                .arg(format!("src/{name}.m"))
                .arg("-o")
                .arg(&object)
                .status()
                .expect("compile native UI")
                .success()
        );
        objects.push(object);
    }
    assert!(
        Command::new("ar")
            .arg("crs")
            .arg(out.join("libtitle_image.a"))
            .args(objects)
            .status()
            .expect("archive native UI")
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=title_image");
    println!("cargo:rustc-link-lib=framework=AppKit");
}
