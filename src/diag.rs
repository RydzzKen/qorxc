use std::io::IsTerminal;

#[derive(Debug, Clone, Copy)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug)]
pub struct Diag {
    pub code: &'static str,
    pub msg: String,
    pub span: Span,
    pub help: Option<String>,
}

impl Diag {
    pub fn new(code: &'static str, msg: impl Into<String>, span: Span) -> Self {
        Diag { code, msg: msg.into(), span, help: None }
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn print(&self, file: &str, src: &str) {
        let color = std::io::stderr().is_terminal()
            && std::env::var_os("NO_COLOR").map_or(true, |v| v.is_empty());
        let paint = |code: &str, text: &str| {
            if color {
                format!("\x1b[{}m{}\x1b[0m", code, text)
            } else {
                text.to_string()
            }
        };

        let start = self.span.start.min(src.len());
        let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = src[start..].find('\n').map_or(src.len(), |i| start + i);
        let line_no = src[..start].matches('\n').count() + 1;
        let col = src[line_start..start].chars().count() + 1;
        let end = self.span.end.clamp(start, line_end);
        let width = src[start..end].chars().count().max(1);
        let pad = " ".repeat(line_no.to_string().len());
        let bar = paint("1;34", "|");

        let (kind, style) = if self.code.starts_with('W') {
            ("warning", "1;33")
        } else {
            ("error", "1;31")
        };
        eprintln!(
            "{}: {}",
            paint(style, &format!("{}[{}]", kind, self.code)),
            paint("1;37", &self.msg)
        );
        eprintln!("{} {} {}:{}:{}", pad, paint("1;34", "-->"), file, line_no, col);
        eprintln!("{} {}", pad, bar);
        eprintln!(
            "{} {} {}",
            paint("1;34", &line_no.to_string()),
            bar,
            src[line_start..line_end].trim_end_matches('\r')
        );
        eprintln!(
            "{} {} {}{}",
            pad,
            bar,
            " ".repeat(col - 1),
            paint(style, &"^".repeat(width))
        );
        if let Some(help) = &self.help {
            eprintln!("{} {}", pad, paint("1;36", &format!("= help: {}", help)));
        }
        eprintln!();
    }
}
