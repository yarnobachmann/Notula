fn main() {
    println!("cargo:rerun-if-changed=app/Notula.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("app/Notula.ico");
    res.compile().expect("Windows resources");
}
