fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        embed_resource::compile("aether.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("failed to embed Windows application icon");
    }
}
