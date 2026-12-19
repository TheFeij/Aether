fn main() {
    let p = rfd::FileDialog::new()
        .set_title("Choose music folder")
        .set_directory("/tmp/opencode")
        .pick_folder();
    println!("RESULT={:?}", p);
}
