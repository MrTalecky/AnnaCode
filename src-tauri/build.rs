fn main() {
    println!("cargo:rerun-if-changed=macos/artifact-app.swift");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let architecture = std::env::var("CARGO_CFG_TARGET_ARCH").expect("target architecture");
        let architecture = if architecture == "aarch64" {
            "arm64"
        } else {
            &architecture
        };
        let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("build output"))
            .join("artifact-app");
        let result = std::process::Command::new("xcrun")
            .args([
                "swiftc",
                "-O",
                "-target",
                &format!("{architecture}-apple-macos11.0"),
            ])
            .arg("macos/artifact-app.swift")
            .arg("-o")
            .arg(output)
            .status()
            .expect("run the Swift compiler");
        assert!(result.success(), "compile the macOS artifact app");
    }
    tauri_build::build()
}
