fn main() {
    println!("cargo:rerun-if-changed=syntax/scan.h");
    println!("cargo:rerun-if-changed=syntax/scan.c");
    cc::Build::new()
        .file("syntax/scan.c")
        .compile("kataron_scan");
}
