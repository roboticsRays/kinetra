fn main() {
    // The Rust sketch command dispatcher and region solver share the UI thread.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=kinetra.rc");
        println!("cargo:rerun-if-changed=../../assets/ui/kinetra.ico");
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let mut rc;
        let resource;
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            println!("cargo:rustc-link-arg=-Wl,--stack,33554432");
            resource = out.join("kinetra.o");
            rc = std::process::Command::new("windres");
            // The local MinGW bundle has no C preprocessor. This RC needs no macros.
            if cfg!(windows) {
                rc.arg("--preprocessor=more.com");
            }
            rc.args(["-c", "65001", "-i", "kinetra.rc", "-O", "coff", "-o"]).arg(&resource);
        } else {
            println!("cargo:rustc-link-arg=/STACK:33554432");
            resource = out.join("kinetra.res");
            rc = std::process::Command::new("rc.exe");
            rc.args(["/nologo", "/fo"]).arg(&resource).arg("kinetra.rc");
        }
        assert!(rc.status().expect("Windows resource compiler").success());
        println!("cargo:rustc-link-arg={}", resource.display());
    }
}
