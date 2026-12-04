use crate::theme::{self, ColorSchemeMode, Palette};
use iced::font::{Font, Style as FontStyle, Weight};
use iced::widget::text::{self, Span};
use iced::widget::{button, column, container, rich_text, row, text as txt, Space};
use iced::{Alignment, Color, Element, Length};

#[derive(Debug, Clone)]
pub enum MdBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph(String),
    BulletItem(String),
    NumberedItem {
        number: String,
        text: String,
    },
    Blockquote(String),
    CodeBlock {
        language: String,
        code: String,
    },
    HorizontalRule,
}

/// Parse Markdown into blocks, gracefully handling unclosed code fences during streaming.
pub fn parse_markdown(input: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_lines: Vec<&str> = Vec::new();
    let mut para_lines: Vec<&str> = Vec::new();

    let flush_para = |para: &mut Vec<&str>, out: &mut Vec<MdBlock>| {
        if !para.is_empty() {
            out.push(MdBlock::Paragraph(para.join(" ")));
            para.clear();
        }
    };

    for line in input.lines() {
        let trimmed = line.trim();

        if let Some(fence_rest) = trimmed.strip_prefix("```") {
            if in_code {
                blocks.push(MdBlock::CodeBlock {
                    language: std::mem::take(&mut code_lang),
                    code: code_lines.join("\n"),
                });
                code_lines.clear();
                in_code = false;
            } else {
                flush_para(&mut para_lines, &mut blocks);
                code_lang = fence_rest.trim().to_string();
                in_code = true;
            }
            continue;
        }

        if in_code {
            code_lines.push(line);
            continue;
        }

        if trimmed.is_empty() {
            flush_para(&mut para_lines, &mut blocks);
            continue;
        }

        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            flush_para(&mut para_lines, &mut blocks);
            blocks.push(MdBlock::HorizontalRule);
            continue;
        }

        if let Some((level, heading)) = parse_heading(trimmed) {
            flush_para(&mut para_lines, &mut blocks);
            blocks.push(MdBlock::Heading {
                level,
                text: heading.to_string(),
            });
            continue;
        }

        if let Some(quote) = trimmed.strip_prefix("> ") {
            flush_para(&mut para_lines, &mut blocks);
            blocks.push(MdBlock::Blockquote(quote.to_string()));
            continue;
        }

        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            flush_para(&mut para_lines, &mut blocks);
            blocks.push(MdBlock::BulletItem(item.to_string()));
            continue;
        }

        if let Some((num, item)) = parse_numbered_item(trimmed) {
            flush_para(&mut para_lines, &mut blocks);
            blocks.push(MdBlock::NumberedItem {
                number: num.to_string(),
                text: item.to_string(),
            });
            continue;
        }

        para_lines.push(trimmed);
    }

    if in_code {
        blocks.push(MdBlock::CodeBlock {
            language: code_lang,
            code: code_lines.join("\n"),
        });
    } else {
        flush_para(&mut para_lines, &mut blocks);
    }

    blocks
}

fn parse_heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=3).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ') {
        Some((hashes as u8, line[hashes + 1..].trim()))
    } else {
        None
    }
}

fn parse_numbered_item(line: &str) -> Option<(&str, &str)> {
    let dot_pos = line.find(". ")?;
    let prefix = &line[..dot_pos];
    if !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_digit()) {
        Some((prefix, line[dot_pos + 2..].trim()))
    } else {
        None
    }
}

pub fn render_markdown<'a, Message: Clone + 'static>(
    input: &str,
    mode: ColorSchemeMode,
    copied_block: Option<usize>,
    on_copy_code: impl Fn(usize, String) -> Message + 'a,
) -> Element<'a, Message> {
    let blocks = parse_markdown(input);
    let p = Palette::for_mode(mode);
    let mut col = column![].spacing(10).width(Length::Fill);

    let mut code_idx = 0usize;
    for block in blocks {
        match block {
            MdBlock::Heading { level, text } => {
                let size = match level {
                    1 => 17.0,
                    2 => 15.0,
                    _ => 14.0,
                };
                col = col.push(
                    rich_text(inline_spans(&text, p, size, Weight::Semibold))
                        .width(Length::Fill),
                );
            }
            MdBlock::Paragraph(text) => {
                col = col.push(
                    rich_text(inline_spans(&text, p, 13.5, Weight::Normal)).width(Length::Fill),
                );
            }
            MdBlock::BulletItem(text) => {
                let item_row = row![
                    txt("•")
                        .size(13.5)
                        .color(p.secondary_accent)
                        .width(Length::Fixed(14.0)),
                    rich_text(inline_spans(&text, p, 13.5, Weight::Normal)).width(Length::Fill),
                ]
                .spacing(6)
                .align_y(Alignment::Start);
                col = col.push(item_row);
            }
            MdBlock::NumberedItem { number, text } => {
                let item_row = row![
                    txt(format!("{number}."))
                        .size(13.0)
                        .color(p.secondary_accent)
                        .width(Length::Fixed(22.0)),
                    rich_text(inline_spans(&text, p, 13.5, Weight::Normal)).width(Length::Fill),
                ]
                .spacing(6)
                .align_y(Alignment::Start);
                col = col.push(item_row);
            }
            MdBlock::Blockquote(text) => {
                let quote = container(
                    row![
                        container(Space::new(2, 16))
                            .style(move |_| container::Style {
                                background: Some(p.secondary_accent.into()),
                                ..Default::default()
                            }),
                        rich_text(inline_spans(&text, p, 13.0, Weight::Normal))
                            .width(Length::Fill),
                    ]
                    .spacing(10),
                )
                .padding([4, 8]);
                col = col.push(quote);
            }
            MdBlock::HorizontalRule => {
                col = col.push(
                    container(Space::new(Length::Fill, 1))
                        .width(Length::Fill)
                        .style(theme::hairline_divider(mode)),
                );
            }
            MdBlock::CodeBlock { language, code } => {
                let idx = code_idx;
                code_idx += 1;
                let lang_label = if language.is_empty() {
                    "code".to_string()
                } else {
                    language.clone()
                };
                let is_copied = copied_block == Some(idx);
                let copy_label = if is_copied { "Copied" } else { "Copy" };
                let code_for_copy = code.clone();

                let header = container(
                    row![
                        txt(lang_label)
                            .size(11.5)
                            .font(Font::MONOSPACE)
                            .color(p.text_muted),
                        Space::with_width(Length::Fill),
                        button(txt(copy_label).size(11.5))
                            .padding([3, 8])
                            .style(theme::ghost_button(mode))
                            .on_press(on_copy_code(idx, code_for_copy)),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .width(Length::Fill)
                .style(theme::code_header_container(mode));

                let highlighted = highlight_code(&code, &language, p);
                let code_body = container(
                    rich_text(highlighted)
                        .width(Length::Fill),
                )
                .padding([10, 12])
                .width(Length::Fill);

                let block_box = container(column![header, code_body])
                    .width(Length::Fill)
                    .style(theme::code_block_container(mode));

                col = col.push(block_box);
            }
        }
    }

    col.into()
}

/// Parse inline markdown (`**bold**`, `*italic*`, `` `code` ``, `[label](url)`) into Iced `Span`s.
fn inline_spans<'a, Message: 'static>(
    input: &str,
    p: Palette,
    size: f32,
    base_weight: Weight,
) -> Vec<Span<'a, Message>> {
    let mut spans: Vec<Span<'a, Message>> = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    let mut plain = String::new();

    let base_font = Font {
        weight: base_weight,
        ..Font::DEFAULT
    };

    let flush_plain = |buf: &mut String, out: &mut Vec<Span<'a, Message>>| {
        if !buf.is_empty() {
            out.push(
                text::Span::new(std::mem::take(buf))
                    .size(size)
                    .font(base_font)
                    .color(p.text_primary),
            );
        }
    };

    while i < chars.len() {
        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(end) = find_char(&chars, i + 1, '`') {
                flush_plain(&mut plain, &mut spans);
                let code_text: String = chars[i + 1..end].iter().collect();
                spans.push(
                    text::Span::new(code_text)
                        .size(size - 0.5)
                        .font(Font::MONOSPACE)
                        .color(p.secondary_accent),
                );
                i = end + 1;
                continue;
            }
        }

        // Bold: **...**
        if i + 1 < chars.len() && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = find_double(&chars, i + 2, '*') {
                flush_plain(&mut plain, &mut spans);
                let bold_text: String = chars[i + 2..end].iter().collect();
                spans.push(
                    text::Span::new(bold_text)
                        .size(size)
                        .font(Font {
                            weight: Weight::Semibold,
                            ..Font::DEFAULT
                        })
                        .color(p.text_primary),
                );
                i = end + 2;
                continue;
            }
        }

        // Italic: *...*
        if chars[i] == '*' {
            if let Some(end) = find_char(&chars, i + 1, '*') {
                flush_plain(&mut plain, &mut spans);
                let italic_text: String = chars[i + 1..end].iter().collect();
                spans.push(
                    text::Span::new(italic_text)
                        .size(size)
                        .font(Font {
                            style: FontStyle::Italic,
                            weight: base_weight,
                            ..Font::DEFAULT
                        })
                        .color(p.text_secondary),
                );
                i = end + 1;
                continue;
            }
        }

        // Markdown link: [label](url)
        if chars[i] == '[' {
            if let Some(close_bracket) = find_char(&chars, i + 1, ']') {
                if chars.get(close_bracket + 1) == Some(&'(') {
                    if let Some(close_paren) = find_char(&chars, close_bracket + 2, ')') {
                        flush_plain(&mut plain, &mut spans);
                        let label: String = chars[i + 1..close_bracket].iter().collect();
                        spans.push(
                            text::Span::new(label)
                                .size(size)
                                .font(base_font)
                                .color(p.secondary_accent)
                                .underline(true),
                        );
                        i = close_paren + 1;
                        continue;
                    }
                }
            }
        }

        plain.push(chars[i]);
        i += 1;
    }

    flush_plain(&mut plain, &mut spans);
    if spans.is_empty() {
        spans.push(text::Span::new("").size(size));
    }
    spans
}

fn find_char(chars: &[char], start: usize, target: char) -> Option<usize> {
    (start..chars.len()).find(|&idx| chars[idx] == target)
}

fn find_double(chars: &[char], start: usize, target: char) -> Option<usize> {
    if chars.len() < 2 {
        return None;
    }
    (start..chars.len() - 1).find(|&idx| chars[idx] == target && chars[idx + 1] == target)
}

/// Lightweight, fast syntax highlighter for fenced code blocks.
fn highlight_code<'a, Message: 'static>(code: &str, language: &str, p: Palette) -> Vec<Span<'a, Message>> {
    let mut spans: Vec<Span<'a, Message>> = Vec::new();
    let lang = language.to_ascii_lowercase();
    let is_hash_comment = matches!(
        lang.as_str(),
        "py" | "python" | "sh" | "bash" | "zsh" | "toml" | "yaml" | "yml"
    );

    let lines: Vec<&str> = code.split('\n').collect();
    for (line_idx, line) in lines.iter().enumerate() {
        let mut i = 0usize;
        let chars: Vec<char> = line.chars().collect();

        while i < chars.len() {
            // Line comments: // or #
            if (chars[i] == '/' && chars.get(i + 1) == Some(&'/'))
                || (is_hash_comment && chars[i] == '#')
            {
                let rest: String = chars[i..].iter().collect();
                spans.push(make_code_span(rest, p.syn_comment));
                break;
            }

            // String literals: "..." or '...'
            if chars[i] == '"' || chars[i] == '\'' {
                let quote = chars[i];
                let mut end = i + 1;
                while end < chars.len() {
                    if chars[end] == '\\' && end + 1 < chars.len() {
                        end += 2;
                        continue;
                    }
                    if chars[end] == quote {
                        end += 1;
                        break;
                    }
                    end += 1;
                }
                let s: String = chars[i..end].iter().collect();
                spans.push(make_code_span(s, p.syn_string));
                i = end;
                continue;
            }

            // Numbers
            if chars[i].is_ascii_digit()
                && (i == 0 || !chars[i - 1].is_ascii_alphanumeric() && chars[i - 1] != '_')
            {
                let mut end = i + 1;
                while end < chars.len()
                    && (chars[end].is_ascii_alphanumeric()
                        || chars[end] == '.'
                        || chars[end] == '_')
                {
                    end += 1;
                }
                let num: String = chars[i..end].iter().collect();
                spans.push(make_code_span(num, p.syn_number));
                i = end;
                continue;
            }

            // Identifiers / Keywords / Types / Functions
            if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
                let mut end = i + 1;
                while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_')
                {
                    end += 1;
                }
                let ident: String = chars[i..end].iter().collect();
                let color = if is_keyword(&ident) {
                    p.syn_keyword
                } else if chars.get(end) == Some(&'(') {
                    p.syn_function
                } else if ident.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                    p.syn_type
                } else {
                    p.text_primary
                };
                spans.push(make_code_span(ident, color));
                i = end;
                continue;
            }

            // Punctuation / Whitespace
            let mut end = i + 1;
            while end < chars.len()
                && !chars[end].is_ascii_alphanumeric()
                && chars[end] != '_'
                && chars[end] != '"'
                && chars[end] != '\''
                && chars[end] != '/'
                && !(is_hash_comment && chars[end] == '#')
            {
                end += 1;
            }
            let punct: String = chars[i..end].iter().collect();
            spans.push(make_code_span(punct, p.text_secondary));
            i = end;
        }

        if line_idx + 1 < lines.len() {
            spans.push(make_code_span("\n".to_string(), p.text_primary));
        }
    }

    if spans.is_empty() {
        spans.push(make_code_span(String::new(), p.text_primary));
    }
    spans
}

fn make_code_span<'a, Message>(text: String, color: Color) -> Span<'a, Message> {
    text::Span::new(text)
        .size(12.5)
        .font(Font::MONOSPACE)
        .color(color)
}

fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "fn" | "let"
            | "mut"
            | "const"
            | "pub"
            | "struct"
            | "enum"
            | "impl"
            | "trait"
            | "use"
            | "mod"
            | "match"
            | "if"
            | "else"
            | "for"
            | "while"
            | "loop"
            | "return"
            | "async"
            | "await"
            | "self"
            | "Self"
            | "true"
            | "false"
            | "None"
            | "Some"
            | "Ok"
            | "Err"
            | "def"
            | "class"
            | "import"
            | "from"
            | "as"
            | "in"
            | "not"
            | "and"
            | "or"
            | "with"
            | "try"
            | "except"
            | "function"
            | "var"
            | "export"
            | "default"
            | "interface"
            | "type"
            | "null"
            | "undefined"
            | "echo"
            | "fi"
            | "then"
            | "done"
            | "do"
    )
}

#[cfg(test)]
mod tests {
    use super::{parse_markdown, MdBlock};

    #[test]
    fn parses_headings_lists_and_streaming_code_blocks() {
        let md = "# Title\n\nHello **world**\n\n- First\n- Second\n\n```rust\nfn main() {}\n";
        let blocks = parse_markdown(md);
        assert!(matches!(blocks[0], MdBlock::Heading { level: 1, .. }));
        assert!(matches!(blocks[1], MdBlock::Paragraph(_)));
        assert!(matches!(blocks[2], MdBlock::BulletItem(_)));
        assert!(matches!(blocks[3], MdBlock::BulletItem(_)));
        assert!(matches!(
            &blocks[4],
            MdBlock::CodeBlock { language, code } if language == "rust" && code == "fn main() {}"
        ));
    }
}
