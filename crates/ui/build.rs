//! Puts the program's icon into it and sets the size of its stack.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=assets/icons/app.rc");
    println!("cargo::rerun-if-changed=assets/icons/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The size GPUI Kit links its own programs with (its .cargo/config.toml).
    println!("cargo::rustc-link-arg-bins=/STACK:8000000");
    // No manifest here: GPUI embeds one, and a program can hold only one.
    embed_resource::compile("assets/icons/app.rc", embed_resource::ParamsIncludeDirs(["assets/icons"]))
        .manifest_required()
        .expect("the icon is compiled into a resource");
}
