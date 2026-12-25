//! Source-preserving operations for annotated ranges. The formatter never
//! rewrites Perl expressions, string literals, POD or comments.
use super::Document;

impl Document {
    pub fn package_at(&self, at: usize) -> &str {
        let entries = self.packages.get_or_init(|| {
            self.root()
                .children()
                .into_iter()
                .filter(|n| n.kind() == "package_statement")
                .map(|n| (n.span().start, n.get("name").to_owned()))
                .collect()
        });
        let end = entries.partition_point(|(pos, _)| *pos <= at);
        entries[..end].last().map_or("main", |(_, p)| p)
    }
    pub fn formatted(&self) -> String {
        let mut source = self.text.clone();
        let Some(c) = self.root().contracts() else {
            return source;
        };
        for region in c.regions.iter().rev() {
            let raw = &self.text[region.clone()];
            let prefix = raw.split_once('=').map_or(raw, |(head, _)| {
                if ["def", "impl", "data"].iter().any(|s| raw.starts_with(s)) {
                    head
                } else {
                    raw
                }
            });
            if prefix.contains(['\'', '"', '#', '\n', '\r', '{', '}']) {
                continue;
            }
            let mut s = String::new();
            let mut tail = prefix;
            while let Some(ch) = tail.chars().next() {
                if tail.starts_with("::") {
                    s.push_str("::");
                    tail = &tail[2..];
                    continue;
                }
                if matches!(ch, ':' | ',') {
                    s.truncate(s.trim_end().len());
                    s.push(ch);
                    s.push(' ');
                    tail = tail[1..].trim_start()
                } else {
                    s.push(ch);
                    tail = &tail[ch.len_utf8()..]
                }
            }
            source.replace_range(region.start..region.start + prefix.len(), &s)
        }
        source
    }
}
