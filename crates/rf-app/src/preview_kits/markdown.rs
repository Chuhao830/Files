//! Markdown text-cleaning helpers used by the retained preview pane.

/// The title of a GitHub alert (`> [!NOTE]`); in the interface's language.
fn alert_title(kind: &str) -> Option<&'static str> {
    let kind = kind.to_ascii_uppercase();
    match kind.as_str() {
        "NOTE" => Some(crate::i18n::tx("Not", "Note")),
        "TIP" => Some(crate::i18n::tx("İpucu", "Tip")),
        "IMPORTANT" => Some(crate::i18n::tx("Önemli", "Important")),
        "WARNING" => Some(crate::i18n::tx("Uyarı", "Warning")),
        "CAUTION" => Some(crate::i18n::tx("Dikkat", "Caution")),
        _ => None,
    }
}

pub(crate) fn github_alerts(md: &str) -> String {
    let mut out = String::with_capacity(md.len() + 64);
    let mut fence: Option<&str> = None;
    for line in md.lines() {
        let t = line.trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
        } else if t.starts_with("```") || t.starts_with("~~~") {
            fence = Some(&t[..3]);
        } else if let Some(rest) = t.strip_prefix('>')
            && let Some(inner) = rest.trim_start().strip_prefix("[!")
            && let Some((kind, after)) = inner.split_once(']')
            && let Some(title) = alert_title(kind)
        {
            let indent = &line[..line.len() - t.len()];
            let after = after.trim();
            out.push_str(indent);
            out.push_str("> **");
            out.push_str(title);
            out.push_str("**");
            if !after.is_empty() {
                out.push(' ');
                out.push_str(after);
            }
            // (a line of its own, so the text under the title starts a new line in the quote)
            out.push_str(indent);
            out.push_str(">\n");
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The HTML blocks of a Markdown text (a README's `<p align="center">` with its links and badges) as plain Markdown.
pub(crate) fn html_blocks_as_text(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let (mut fence, mut in_block, mut in_comment, mut prev_blank) = (None::<&str>, false, false, true);
    for line in md.lines() {
        let t = line.trim_start();
        let lead = line.len() - t.len();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
        } else if !in_block && !in_comment && lead < 4 && (t.starts_with("```") || t.starts_with("~~~")) {
            fence = Some(&t[..3]);
        } else if t.is_empty() && !in_comment {
            in_block = false;
        } else if in_block || in_comment || (lead < 4 && starts_html_block(t, prev_blank)) {
            in_block = true;
            let text = strip_tags(line, &mut in_comment);
            let text = text.trim();
            if !text.is_empty() {
                out.push_str(text);
                out.push('\n');
            }
            prev_blank = false;
            continue;
        }
        prev_blank = t.is_empty();
        out.push_str(line);
        out.push('\n');
    }
    if !md.ends_with('\n') {
        out.pop();
    }
    out
}

fn starts_html_block(t: &str, prev_blank: bool) -> bool {
    if t.starts_with("<!--") {
        return true;
    }
    let Some(rest) = t.strip_prefix('<') else { return false };
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    if name.is_empty() || !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return false;
    }
    const BLOCK: &[&str] = &[
        "p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "table", "thead", "tbody", "tr", "td", "th", "ul", "ol", "li", "details", "summary",
        "center", "blockquote", "section", "header", "footer", "nav", "hr", "pre", "dl", "dt", "dd", "figure", "figcaption",
    ];
    BLOCK.contains(&name.as_str()) || prev_blank
}

/// A line of an HTML block as Markdown text. `in_comment`: a `<!--` not yet closed, carried from line to line.
fn strip_tags(line: &str, in_comment: &mut bool) -> String {
    let mut out = String::new();
    let mut link: Option<(usize, String)> = None;
    let mut s = line;
    loop {
        if *in_comment {
            match s.find("-->") {
                Some(i) => {
                    *in_comment = false;
                    s = &s[i + 3..];
                }
                None => break,
            }
        }
        let Some(i) = s.find('<') else {
            out.push_str(s);
            break;
        };
        out.push_str(&s[..i]);
        s = &s[i..];
        if s.starts_with("<!--") {
            *in_comment = true;
            s = &s[4..];
            continue;
        }
        let Some(end) = s.find('>') else {
            // a lone "<" is text
            out.push_str(s);
            break;
        };
        let tag = &s[1..end];
        s = &s[end + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        match (name.as_str(), closing) {
            ("a", false) => link = attr(tag, "href").map(|h| (out.len(), h)),
            ("a", true) => {
                // (a link whose start is gone, a heading's marker having replaced it, stays plain text)
                if let Some((at, href)) = link.take()
                    && let Some(text) = out.get(at..).map(|t| t.trim().to_string())
                {
                    out.truncate(at);
                    if !text.is_empty() {
                        out.push_str(&format!("[{text}]({href})"));
                    }
                }
            }
            ("b" | "strong", _) => out.push_str("**"),
            ("i" | "em", _) => out.push('*'),
            ("img", _) => out.push_str(&attr(tag, "alt").unwrap_or_default()),
            (h, false) if h.len() == 2 && h.starts_with('h') && h.as_bytes()[1].is_ascii_digit() && out.trim().is_empty() => {
                out.clear();
                // (a link opened before the heading began has lost its start: its text stays plain)
                link = None;
                out.push_str(&"#".repeat(usize::from(h.as_bytes()[1] - b'0')));
                out.push(' ');
            }
            _ => out.push(' '),
        }
    }
    // (spaces left by dropped tags: one is enough)
    let mut tidy = String::with_capacity(out.len());
    for c in out.chars() {
        if !(c == ' ' && tidy.ends_with(' ')) {
            tidy.push(c);
        }
    }
    tidy
}

/// The value of attribute `name` in a tag's text (`a href="x"`), quoted with `"` or `'`.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name).map(|i| i + from) {
        let before_ok = i == 0 || lower.as_bytes()[i - 1].is_ascii_whitespace();
        let rest = tag[i + name.len()..].trim_start();
        if before_ok && let Some(rest) = rest.strip_prefix('=') {
            let rest = rest.trim_start();
            let q = rest.chars().next()?;
            if q == '"' || q == '\'' {
                return rest[1..].find(q).map(|e| rest[1..1 + e].to_string());
            }
            return Some(rest.split_whitespace().next().unwrap_or("").to_string());
        }
        from = i + name.len();
    }
    None
}
