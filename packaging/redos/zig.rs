//! Windows shim for cc-rs and rustc. An executable also handles long linker arguments.
use std::{env, process::Command};

fn main() {
    let exe = env::current_exe().unwrap();
    let mut zig = Command::new(exe.parent().unwrap().join("../toolcc/ziglang/zig.exe"));
    if exe.file_stem().unwrap() == "ar" {
        zig.arg("ar");
    } else {
        zig.args(["cc", "-target", "x86_64-linux-gnu.2.17"]);
    }
    // cc-rs passes the Rust triple to Clang. Zig uses the target spelling above.
    zig.args(
        env::args_os()
            .skip(1)
            .filter(|a| a != "--target=x86_64-unknown-linux-gnu"),
    );
    std::process::exit(zig.status().expect("zig").code().unwrap_or(1));
}
