//! The Windows executables' icon and name: Windows names an application by
//! its `FileDescription`, which winresource would fill with the package name.
//! And whether the window's text faces are here to be built in.

use std::path::Path;

/// The faces of the font pack, which are too large for the package on
/// crates.io and are left out of it.
const TEXT_FACES: [&str; 4] = [
    "assets/fonts/wenkai/LXGWWenKaiMonoTC-Regular.ttf",
    "assets/fonts/wenkai/LXGWWenKaiMonoTC-Medium.ttf",
    "assets/fonts/sarasa/SarasaMonoTC-Regular.ttf",
    "assets/fonts/sarasa/SarasaMonoTC-Bold.ttf",
];

fn main() {
    println!("cargo:rustc-check-cfg=cfg(built_in_faces)");
    for face in TEXT_FACES {
        println!("cargo:rerun-if-changed={face}");
    }
    if TEXT_FACES.iter().all(|face| Path::new(face).is_file()) {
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
