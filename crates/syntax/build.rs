fn main() {
    println!("cargo:rerun-if-changed=native");
    cc::Build::new()
        .file("native/scan.c")
        .compile("kataron_scan");
}
