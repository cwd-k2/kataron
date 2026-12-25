use crate::Span;

// Mirrors native/scan.h. A successful probe contains only spans into the
// supplied suffix. Names and type judgments stay in the Rust frontend.
#[repr(C)]
#[derive(Clone, Default)]
pub(super) struct Part {
    pub(super) kind: usize,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) key: usize,
}
unsafe extern "C" {
    fn kt_variant(src: *const u8, size: usize, next: *mut usize, out: *mut Part) -> i32;
    fn kt_scan(
        word: *const u8,
        len: usize,
        src: *const u8,
        size: usize,
        out: *mut Part,
        capacity: usize,
        end: *mut usize,
    ) -> i32;
}
pub fn variants(rhs: &str, offset: usize) -> Result<Vec<(Span, &str)>, String> {
    let mut pos = 0;
    let mut result = Vec::new();
    loop {
        let mut p = Part::default();
        // SAFETY: the input slice is borrowed for this call only. Each
        // output is a separate writable local of the declared C layout.
        if unsafe { kt_variant(rhs.as_ptr(), rhs.len(), &mut pos, &mut p) } == 0 {
            return Err("invalid constructor list".into());
        }
        result.push((offset + p.start..offset + p.end, &rhs[p.start..p.end]));
        if pos == rhs.len() {
            return Ok(result);
        }
    }
}
pub(super) fn scan(word: &str, tail: &str, parts: &mut Vec<Part>) -> Option<(usize, usize)> {
    let mut end = 0;
    let count = loop {
        // SAFETY: the two slices outlive the call, lengths are byte counts,
        // and the writable array and end offset are exclusive. Nothing escapes.
        let n = unsafe {
            kt_scan(
                word.as_ptr(),
                word.len(),
                tail.as_ptr(),
                tail.len(),
                parts.as_mut_ptr(),
                parts.len(),
                &mut end,
            )
        };
        match n {
            -2 => parts.resize(parts.len().max(1) * 2, Part::default()),
            ..=0 => return None,
            n => break n as usize,
        }
    };
    Some((count, end))
}
