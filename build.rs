fn main() {
    for file in [
        "native/panel.h",
        "native/panel_darwin.h",
        "native/panel_windows.h",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            // Keep LLVM-MinGW's unwind runtime inside the standalone plugin.
            println!("cargo:rustc-link-arg=-static");
        }
        for path in ["native/bar.h", "native/trend.h", "native/bar_windows.c"] {
            println!("cargo:rerun-if-changed={path}");
        }
        cc::Build::new()
            .file("native/bar_windows.c")
            .flag_if_supported("/utf-8")
            .compile("speedbar_ui");
        for lib in ["user32", "gdi32", "advapi32", "shcore", "comdlg32"] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // @available checks in AppKit need the compiler runtime even with
        // Rust's -nodefaultlibs. Use the selected Xcode toolchain.
        let resource = cc::Build::new()
            .get_compiler()
            .to_command()
            .arg("--print-resource-dir")
            .output()
            .expect("clang resource directory");
        assert!(resource.status.success());
        println!(
            "cargo:rustc-link-search=native={}/lib/darwin",
            String::from_utf8_lossy(&resource.stdout).trim()
        );
        for path in ["native/bar.h", "native/trend.h", "native/bar_darwin.m"] {
            println!("cargo:rerun-if-changed={path}");
        }
        cc::Build::new()
            .file("native/bar_darwin.m")
            .flag("-fblocks")
            .compile("speedbar_ui");
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
        for framework in ["Cocoa", "CoreGraphics", "QuartzCore", "ColorSync"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
}
