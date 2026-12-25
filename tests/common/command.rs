use std::{
    io::Write,
    process::{Command, Output, Stdio},
};
pub fn cli(mode: &str, src: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_kataron"));
    command.args(mode.split_ascii_whitespace());
    if !matches!(mode, "fmt" | "materialize") {
        command.arg("--no-project-rules");
    }
    let mut p = command
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin.take().unwrap().write_all(src.as_bytes()).unwrap();
    p.wait_with_output().unwrap()
}
pub fn ok(mode: &str, src: &str) -> String {
    let out = cli(mode, src);
    assert!(
        out.status.success(),
        "{mode}: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
