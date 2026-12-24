//! The Windows executables' icon and name: Windows names an application by
//! its `FileDescription`, which winresource would fill with the package name.
//! And whether the window's text faces are here to be built in.

use std::path::Path;

fn main() {
    // The package on crates.io has neither folder, as they are over its size
    // limit. One that lacks a face fails the build, which names the file.
    // `cargo package` in a clone leaves that answer to the clone's next debug
    // build: run `cargo clean -p langdu` after it.
    println!("cargo:rerun-if-changed=assets/fonts");
    println!("cargo:rustc-check-cfg=cfg(built_in_faces)");
    let text_faces = ["assets/fonts/sarasa", "assets/fonts/wenkai"];
    if text_faces.iter().any(|dir| Path::new(dir).is_dir()) {
        println!("cargo:rustc-cfg=built_in_faces");
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
    // `i18n!` reads these as it expands and tells cargo of none of them.
    println!("cargo:rerun-if-changed=assets/locales");
    // `cfg(windows)` is the host's, so the target is asked too: a build for
    // another system embeds nothing.
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .set("ProductName", "LangDu")
            .set("FileDescription", "LangDu")
            .compile()
            .expect("the icon compiles into the executables' resources");
    }
}
