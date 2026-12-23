fn main() {
    println!("cargo:rerun-if-changed=packaging/windows.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        // quad-snd declares its JavaScript functions as plain C externs.
        println!("cargo:rustc-link-arg-bin=cuongbro-client=--import-undefined");
        println!("cargo:rustc-link-arg-bin=cuongbro-client=--strip-debug");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for(
            "packaging/windows.rc",
            ["cuongbro-client"],
            embed_resource::NONE,
        )
        .manifest_required()
        .expect("could not embed the Ngọc Rồng Chill app icon");
    }
}
