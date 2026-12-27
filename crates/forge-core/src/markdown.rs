//! Lightweight Markdown block parser shared by the live renderer and codegen so
//! `Text` nodes look the same in the canvas and in exported Rust.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownKind {
    Paragraph,
    Heading,
    Bullet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownLine {
    pub kind: MarkdownKind,
    pub text: String,
}

/// Strip common inline Markdown markers (`**bold**`, `` `code` ``, `*italic*`)
/// leaving readable plain text.
pub fn strip_inline_markdown(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' | '_' | '`' if i + 1 < chars.len() && chars[i + 1] == chars[i] => {
                i += 2;
            }
            '*' | '`' => {
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Split Markdown text into display blocks. Headings (`#`..`####`) become
/// `Heading`, lines starting with `- `, `* ` or `+ ` become `Bullet`, blank
/// lines separate paragraphs and a single newline inside a paragraph becomes a
/// space-joined continuation.
pub fn markdown_lines(input: &str) -> Vec<MarkdownLine> {
    let mut lines: Vec<MarkdownLine> = Vec::new();
    for raw_line in input.replace("\r\n", "\n").split('\n') {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            let rest = rest.trim_start_matches('#').trim();
            if !rest.is_empty() {
                lines.push(MarkdownLine {
                    kind: MarkdownKind::Heading,
                    text: strip_inline_markdown(rest),
                });
                continue;
            }
        }
        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            lines.push(MarkdownLine {
                kind: MarkdownKind::Bullet,
                text: strip_inline_markdown(rest.trim()),
            });
            continue;
        }
        let text = strip_inline_markdown(trimmed);
        if let Some(last) = lines.last_mut() {
            if last.kind == MarkdownKind::Paragraph {
                last.text.push(' ');
                last.text.push_str(&text);
                continue;
            }
        }
        lines.push(MarkdownLine {
            kind: MarkdownKind::Paragraph,
            text,
        });
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_bullets_and_paragraphs() {
        let lines = markdown_lines(
            "# Title\n\nHello **bold** world\ncontinued here.\n- First `item`\n- Second\n",
        );
        assert_eq!(
            lines,
            vec![
                MarkdownLine {
                    kind: MarkdownKind::Heading,
                    text: "Title".into()
                },
                MarkdownLine {
                    kind: MarkdownKind::Paragraph,
                    text: "Hello bold world continued here.".into()
                },
                MarkdownLine {
                    kind: MarkdownKind::Bullet,
                    text: "First item".into()
                },
                MarkdownLine {
                    kind: MarkdownKind::Bullet,
                    text: "Second".into()
                },
            ]
        );
    }

    #[test]
    fn empty_input_yields_no_lines() {
        assert!(markdown_lines("   \n\n ").is_empty());
        assert_eq!(strip_inline_markdown("**a** __b__ `c` *d*"), "a b c d");
    }
}
