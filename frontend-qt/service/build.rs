fn main() {
    #[cfg(target_os = "macos")]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
            && std::env::var("CARGO_FEATURE_COMMERCIAL_REMOTE").is_ok()
            && std::path::Path::new("native/remote_mac.m").exists()
        {
            println!("cargo:rerun-if-changed=native/remote_mac.m");
            cc::Build::new()
                .file("native/remote_mac.m")
                .flag("-fobjc-arc")
                .flag("-Wno-deprecated-declarations")
                .compile("mipo_host_remote_mac");
            println!("cargo:rustc-link-lib=framework=AppKit");
            println!("cargo:rustc-link-lib=framework=ApplicationServices");
            println!("cargo:rustc-link-lib=framework=CoreGraphics");
            println!("cargo:rustc-link-lib=framework=CoreMedia");
            println!("cargo:rustc-link-lib=framework=CoreVideo");
            println!("cargo:rustc-link-lib=framework=ImageIO");
            println!("cargo:rustc-link-lib=framework=Foundation");
            println!("cargo:rustc-link-lib=framework=Security");
            println!("cargo:rustc-link-lib=framework=ScreenCaptureKit");
        }
    }
}
