use crate::diag::{Diag, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Lit(String),
    Var(String, usize, usize), // name, start, end
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Ident(String),
    Int(u64),
    Char(char),
    Str(Vec<Part>),
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Arrow,
    LArrow,
    Minus,
    MinusEq,
    Plus,
    PlusEq,
    Star,
    StarEq,
    Slash,
    SlashEq,
    Percent,
    PercentEq,
    Assign,
    FatArrow,
    EqEq,
    Bang,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    Amp,
    AmpAmp,
    Pipe,
    PipePipe,
    Comma,
    Dot,
    DotDot,
    DotDotEq,
    Colon,
    Question,
    Hash,
    Newline,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

pub fn lex(src: &str) -> Result<(Vec<Token>, Vec<Diag>), Diag> {
    let chars: Vec<(usize, char)> = src.char_indices().collect();
    let at = |i: usize| chars.get(i).map(|c| c.1);
    let pos = |i: usize| chars.get(i).map_or(src.len(), |c| c.0);
    let mut out = Vec::new();
    let warnings = Vec::new();
    let mut i = 0;

    while let Some(c) = at(i) {
        let start = pos(i);
        let tok = match c {
            ' ' | '\t' | '\r' => {
                i += 1;
                continue;
            }
            '/' if at(i + 1) == Some('/') => {
                while at(i).map_or(false, |c| c != '\n') {
                    i += 1;
                }
                continue;
            }
            ';' => {
                i += 1;
                Tok::Newline
            }
            '\n' => { i += 1; Tok::Newline }
            '(' => { i += 1; Tok::LParen }
            ')' => { i += 1; Tok::RParen }
            '{' => { i += 1; Tok::LBrace }
            '}' => { i += 1; Tok::RBrace }
            '[' => { i += 1; Tok::LBracket }
            ']' => { i += 1; Tok::RBracket }
            ',' => { i += 1; Tok::Comma }
            '.' if at(i + 1) == Some('.') => {
                if at(i + 2) == Some('=') { i += 3; Tok::DotDotEq } else { i += 2; Tok::DotDot }
            }
            '.' => { i += 1; Tok::Dot }
            ':' => { i += 1; Tok::Colon }
            '?' => { i += 1; Tok::Question }
            '#' => { i += 1; Tok::Hash }
            '+' if at(i + 1) == Some('=') => { i += 2; Tok::PlusEq }
            '+' => { i += 1; Tok::Plus }
            '*' if at(i + 1) == Some('=') => { i += 2; Tok::StarEq }
            '*' => { i += 1; Tok::Star }
            '%' if at(i + 1) == Some('=') => { i += 2; Tok::PercentEq }
            '%' => { i += 1; Tok::Percent }
            '/' if at(i + 1) == Some('=') => { i += 2; Tok::SlashEq }
            '/' => { i += 1; Tok::Slash }
            '-' if at(i + 1) == Some('>') => { i += 2; Tok::Arrow }
            '-' if at(i + 1) == Some('=') => { i += 2; Tok::MinusEq }
            '-' => { i += 1; Tok::Minus }
            '=' if at(i + 1) == Some('=') => { i += 2; Tok::EqEq }
            '=' if at(i + 1) == Some('>') => { i += 2; Tok::FatArrow }
            '=' => { i += 1; Tok::Assign }
            '!' if at(i + 1) == Some('=') => { i += 2; Tok::BangEq }
            '!' => { i += 1; Tok::Bang }
            '<' if at(i + 1) == Some('-') => { i += 2; Tok::LArrow }
            '<' if at(i + 1) == Some('=') => { i += 2; Tok::LtEq }
            '<' => { i += 1; Tok::Lt }
            '>' if at(i + 1) == Some('=') => { i += 2; Tok::GtEq }
            '>' => { i += 1; Tok::Gt }
            '&' if at(i + 1) == Some('&') => { i += 2; Tok::AmpAmp }
            '&' => { i += 1; Tok::Amp }
            '|' if at(i + 1) == Some('|') => { i += 2; Tok::PipePipe }
            '|' => { i += 1; Tok::Pipe }
            '\'' => {
                i += 1;
                let here = pos(i);
                let ch = match at(i) {
                    None | Some('\n') | Some('\'') => {
                        let span = Span { start, end: here + 1 };
                        return Err(Diag::new("E008", "unterminated character literal", span).with_help("close the character literal with `'`"));
                    }
                    Some('\\') => {
                        let esc = match at(i + 1) {
                            Some('n') => '\n',
                            Some('t') => '\t',
                            Some('r') => '\r',
                            Some('0') => '\0',
                            Some('\'') => '\'',
                            Some('"') => '"',
                            Some('\\') => '\\',
                            _ => {
                                let span = Span { start: here, end: here + 1 };
                                return Err(Diag::new("E003", "unknown escape sequence", span).with_help("supported escapes are `\\n`, `\\t`, `\\r`, `\\0`, `\\\"`, `\\'`, and `\\\\`"));
                            }
                        };
                        i += 2;
                        esc
                    }
                    Some(c) => {
                        i += 1;
                        c
                    }
                };
                if at(i) != Some('\'') {
                    let span = Span { start, end: pos(i) };
                    return Err(Diag::new("E008", "unterminated character literal", span));
                }
                i += 1;
                Tok::Char(ch)
            }
            '"' => {
                i += 1;
                let mut parts = Vec::new();
                let mut lit = String::new();
                loop {
                    let here = pos(i);
                    match at(i) {
                        None | Some('\n') => {
                            let span = Span { start, end: here };
                            return Err(Diag::new("E002", "unterminated string", span).with_help("close the string with `\"`; strings cannot span multiple lines"));
                        }
                        Some('"') => { i += 1; break; }
                        Some('\\') => {
                            lit.push(match at(i + 1) {
                                Some('n') => '\n',
                                Some('t') => '\t',
                                Some('r') => '\r',
                                Some('0') => '\0',
                                Some('"') => '"',
                                Some('\\') => '\\',
                                _ => {
                                    let span = Span { start: here, end: here + 1 };
                                    return Err(Diag::new("E003", "unknown escape sequence", span).with_help("supported escapes are `\\n`, `\\t`, `\\r`, `\\0`, `\\\"`, `\\'`, and `\\\\`"));
                                }
                            });
                            i += 2;
                        }
                        Some('{') if at(i + 1) == Some('{') => { lit.push('{'); i += 2; }
                        Some('}') if at(i + 1) == Some('}') => { lit.push('}'); i += 2; }
                        Some('{') => {
                            i += 1;
                            let name_start = pos(i);
                            let mut name = String::new();
                            while let Some(c) = at(i).filter(|c| c.is_ascii_alphanumeric() || *c == '_') {
                                name.push(c);
                                i += 1;
                            }
                            let valid = name.chars().next().map_or(false, |c| !c.is_ascii_digit());
                            if !valid || at(i) != Some('}') {
                                let span = Span { start: here, end: pos(i) };
                                return Err(Diag::new("E005", "`{...}` must contain a variable name", span).with_help("use `{name}` with a valid identifier, or `{{` to write a literal `{`"));
                            }
                            let name_end = pos(i);
                            i += 1;
                            if !lit.is_empty() {
                                parts.push(Part::Lit(std::mem::take(&mut lit)));
                            }
                            parts.push(Part::Var(name, name_start, name_end));
                        }
                        Some('}') => {
                            let span = Span { start: here, end: here + 1 };
                            return Err(Diag::new("E006", "write `}}` to print `}`", span).with_help("a single `}` is reserved for interpolation; use `}}` for a literal brace"));
                        }
                        Some(c) => { lit.push(c); i += 1; }
                    }
                }
                if !lit.is_empty() {
                    parts.push(Part::Lit(lit));
                }
                Tok::Str(parts)
            }
            c if c.is_ascii_digit() => {
                let mut text = String::new();
                // consume digits/letters/_ so we can give a good error for malformed literals
                while let Some(ch) = at(i).filter(|c| c.is_ascii_alphanumeric() || *c == '_') {
                    text.push(ch);
                    i += 1;
                }
                let span = Span { start, end: pos(i) };
                let clean: String = text.chars().filter(|c| *c != '_').collect();
                let (base, digits) = if let Some(rest) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
                    (16, rest)
                } else if let Some(rest) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
                    (2, rest)
                } else if let Some(rest) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
                    (8, rest)
                } else {
                    (10, clean.as_str())
                };
                if digits.is_empty() {
                    return Err(Diag::new("E007", "invalid number", span).with_help("use a decimal, `0x` hex, `0b` binary, or `0o` octal literal"));
                }
                let n = u64::from_str_radix(digits, base)
                    .map_err(|_| Diag::new("E007", "invalid number", span).with_help("check the digits for this number base and remove invalid characters"))?;
                Tok::Int(n)
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let mut name = String::new();
                while let Some(c) = at(i).filter(|c| c.is_ascii_alphanumeric() || *c == '_') {
                    name.push(c);
                    i += 1;
                }
                Tok::Ident(name)
            }
            other => {
                let span = Span { start, end: start + other.len_utf8() };
                return Err(Diag::new("E001", format!("unknown character `{}`", other), span).with_help("remove the character or replace it with a valid Qorx token"));
            }
        };
        out.push(Token { tok, span: Span { start, end: pos(i) } });
    }

    let end = Span { start: src.len(), end: src.len() };
    out.push(Token { tok: Tok::Eof, span: end });
    Ok((out, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prd_examples_tokenize() {
        let prd = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/archive/PRD.md")).unwrap();
        let mut blocks = Vec::new();
        let mut cur = None::<String>;
        for line in prd.lines() {
            if line.trim() == "```qorx" {
                cur = Some(String::new());
                continue;
            }
            if line.trim() == "```" {
                if let Some(b) = cur.take() {
                    blocks.push(b);
                }
                continue;
            }
            if let Some(ref mut b) = cur {
                b.push_str(line);
                b.push('\n');
            }
        }
        assert!(!blocks.is_empty(), "no qorx blocks found");
        for (i, b) in blocks.iter().enumerate() {
            let res = lex(b);
            assert!(res.is_ok(), "block {} failed to tokenize: {:?}\n---\n{}\n---", i + 1, res.err(), b);
        }
    }
}
