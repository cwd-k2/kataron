//! Adapter for the unread portion of a Perl compilation unit. Perl owns
//! module loading and phase order. The checker reads providers as data only.
use kataron::{Workspace, source::module_name};
use kataron_emit::{Backend, Filter, Mode};
use kataron_project::{PerlPath, rules::MANIFEST};
pub(super) fn run(args: Vec<String>) -> Result<u8, String> {
    let src = std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?;
    let mut ws = Workspace::default();
    let manifest = std::path::Path::new(MANIFEST);
    if manifest.is_file() {
        ws.set_rules(kataron_project::rules::load(&[manifest])?);
    }
    let [file, pkg, line, unit, mode, backend, marker, inc @ ..] = args.as_slice() else {
        return Err("invalid filter request".into());
    };
    if kataron::source::is_interface(file) {
        return Err("a .pt interface cannot be run".into());
    }
    let line: usize = line.parse().map_err(|_| "invalid line")?;
    let unit = unit.parse().map_err(|_| "invalid unit")?;
    if !module_name(pkg) || line == 0 || line > 10_000_000 {
        return Err("invalid Perl source location".into());
    }
    let mode = match mode.as_str() {
        "check" => Mode::Check,
        "runtime" => Mode::Runtime,
        "both" => Mode::Both,
        _ => return Err("unknown runtime".into()),
    };
    let backend = match backend.as_str() {
        "native" => Backend::Native,
        "late" => Backend::Late,
        "portable" => Backend::Portable,
        _ => return Err("unknown Perl backend".into()),
    };
    // Preserve the caller's namespace and diagnostic lines without
    // replaying any source already compiled by Perl.
    let prefix = format!("package {pkg};{}", "\n".repeat(line - 1));
    ws.insert(file, format!("{prefix}{src}"));
    // XS pauses before reading payload bytes. Only the syntax tree can
    // distinguish a real boundary from text in a quoted construct.
    if marker != "-1" {
        let offset: usize = marker.parse().map_err(|_| "invalid marker")?;
        if offset >= src.len() {
            return Err("invalid marker offset".into());
        }
        if !ws.docs[file].ends_at_marker(prefix.len() + offset) {
            return Ok(3); // Kataron::Compiler::MORE_SOURCE
        }
    }
    let inc = PerlPath::from_dirs(inc.iter().map(String::as_str));
    kataron_project::load_providers(&mut ws, file, Some(&inc), mode != Mode::Runtime)
        .map_err(|e| e.to_string())?;
    if mode != Mode::Runtime {
        kataron_project::load_installed(&mut ws, &inc, std::path::Path::new("."))
            .map_err(|e| e.to_string())?;
    }
    let request = Filter {
        file,
        line,
        unit,
        mode,
        backend,
        start: prefix.len(),
        elide: std::env::var_os("KATARON_NO_ELISION").as_deref() != Some(std::ffi::OsStr::new("1")),
    };
    let (_, output) = ws.analyze_with(|checked| request.render(checked));
    print!("{}", output?);
    Ok(0)
}
