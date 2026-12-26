fn main() {
    println!("cargo:rerun-if-changed=../music.ico");
    winresource::WindowsResource::new()
        .set_icon("../music.ico")
        .set("FileDescription", "Моя музыка")
        .compile()
        .unwrap();
}
