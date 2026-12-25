//! Use a private source file so Perl inherits the caller's standard input.
//! No shell interpolation, no command-line length limit on generated code.
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    process::Command,
};

struct Script(PathBuf);
impl Drop for Script {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
pub(super) fn run(
    file: &str,
    source: &str,
    include: &[String],
    args: &[String],
) -> Result<u8, String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let id = std::process::id();
    for salt in 0..64 {
        let path = std::env::temp_dir().join(format!("kataron-{id}-{salt}.pl"));
        let mut stream = match options.open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        };
        let script = Script(path);
        let quoted = file.replace('\\', "\\\\").replace('\'', "\\'");
        let written = writeln!(stream, "BEGIN {{ $0='{quoted}' }}\n{source}");
        drop(stream);
        written.map_err(|e| e.to_string())?;
        let status = Command::new("perl")
            .args(include.iter().map(|dir| format!("-I{dir}")))
            .arg(&script.0)
            .args(args)
            .status()
            .map_err(|e| e.to_string())?;
        return Ok(status
            .code()
            .and_then(|i| u8::try_from(i).ok())
            .unwrap_or(1));
    }
    Err("could not create a temporary script".into())
}

/// Run the explicit materialize command's trusted compile-time generator.
pub(super) fn generator(source: &str) -> Result<String, String> {
    use std::process::Stdio;
    let mut child = Command::new("perl")
        .args(["-c", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let sent = child.stdin.take().unwrap().write_all(source.as_bytes());
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    sent.map_err(|e| e.to_string())?;
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}
