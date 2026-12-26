fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/ssai.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/ssai.ico")
        .set("ProductName", "SSAI")
        .set("FileDescription", "SSAI Screenshot Assistant")
        .compile()
        .unwrap();
}
