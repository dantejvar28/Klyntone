//! Pure-Rust Markdown parser and egui renderer for Klyntone AI chat messages.
//!
//! Designed to be streaming-safe (unclosed fences and inline markers never drop
//! text or panic), selectable, and strictly width-bounded so floating windows
//! never grow across frames.

use std::hash::{Hash, Hasher};

use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Rect, Response, RichText, ScrollArea,
    Sense, Stroke, TextFormat, Ui, Vec2, text::LayoutJob,
};

use crate::theme::{font_data, font_ui, font_ui_medium, font_ui_semibold, palette, radius};

const MAX_BLOCKQUOTE_DEPTH: usize = 8;
const MAX_INLINE_DEPTH: usize = 8;
const BODY_FONT_SIZE: f32 = 12.5;

/// Block-level Markdown element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading { level: u8, text: String },
    Paragraph(String),
    CodeBlock { lang: String, code: String },
    Blockquote(Vec<Block>),
    List(Vec<ListItem>),
    HorizontalRule,
}

/// Single item inside an ordered or unordered list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    pub ordered: bool,
    pub number: usize,
    pub indent: usize,
    pub text: String,
}

/// Inline Markdown span inside a paragraph, heading, or list item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineSpan {
    Text(String),
    Code(String),
    Link {
        label: String,
        url: String,
    },
    Styled {
        bold: bool,
        italic: bool,
        strikethrough: bool,
        children: Vec<InlineSpan>,
    },
}

#[derive(Clone, Copy)]
struct InlineStyle {
    font_size: f32,
    bold: bool,
    italic: bool,
    strikethrough: bool,
    color: Color32,
}

/// Renders Markdown `text` into `ui` using Klyntone's theme palette and fonts.
pub fn show_markdown(ui: &mut Ui, text: &str) {
    if text.is_empty() {
        return;
    }
    let available_w = ui.available_width();
    if available_w.is_finite() {
        ui.set_max_width(available_w);
    }
    let blocks = parse_blocks(text);
    show_blocks(ui, &blocks, 0);
}

/// Parses Markdown text into block-level AST nodes.
pub fn parse_blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    parse_blocks_from_lines(&lines, 0)
}

fn parse_blocks_from_lines(lines: &[&str], depth: usize) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }

        // 1. Fenced code block (``` or ~~~). Unclosed fences consume to EOF (streaming-safe).
        if let Some((fence_char, fence_len, lang)) = parse_fence_open(line) {
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() {
                if is_fence_close(lines[i], fence_char, fence_len) {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(Block::CodeBlock {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        // 2. ATX Heading (#, ##, ###, ...).
        if let Some((level, heading_text)) = parse_heading(line) {
            blocks.push(Block::Heading {
                level,
                text: heading_text,
            });
            i += 1;
            continue;
        }

        // 3. Horizontal rule (---, ***, ___). Must be checked before unordered lists (`* ` vs `***`).
        if is_horizontal_rule(line) {
            blocks.push(Block::HorizontalRule);
            i += 1;
            continue;
        }

        // 4. Blockquote (`> `).
        if is_blockquote_line(line) {
            let mut quote_lines = Vec::new();
            while i < lines.len() && is_blockquote_line(lines[i]) {
                quote_lines.push(strip_blockquote_prefix(lines[i]));
                i += 1;
            }
            let inner = if depth < MAX_BLOCKQUOTE_DEPTH {
                parse_blocks_from_lines(&quote_lines, depth + 1)
            } else {
                vec![Block::Paragraph(quote_lines.join("\n"))]
            };
            blocks.push(Block::Blockquote(inner));
            continue;
        }

        // 5. Ordered or unordered list.
        if let Some(first_item) = parse_list_item(line) {
            let mut items = vec![first_item];
            i += 1;
            while i < lines.len() {
                let next = lines[i];
                if next.trim().is_empty() {
                    break;
                }
                if parse_fence_open(next).is_some()
                    || parse_heading(next).is_some()
                    || is_horizontal_rule(next)
                    || is_blockquote_line(next)
                {
                    break;
                }
                if let Some(item) = parse_list_item(next) {
                    items.push(item);
                    i += 1;
                } else if leading_space_count(next) >= 2 {
                    // Continuation line indented under the current list item.
                    if let Some(last) = items.last_mut() {
                        if !last.text.is_empty() {
                            last.text.push('\n');
                        }
                        last.text.push_str(next.trim_start());
                    }
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block::List(items));
            continue;
        }

        // 6. Paragraph: collect consecutive prose lines until blank line or block starter.
        let mut para_lines = vec![line.trim_end()];
        i += 1;
        while i < lines.len() {
            let next = lines[i];
            if next.trim().is_empty()
                || parse_fence_open(next).is_some()
                || parse_heading(next).is_some()
                || is_horizontal_rule(next)
                || is_blockquote_line(next)
                || parse_list_item(next).is_some()
            {
                break;
            }
            para_lines.push(next.trim_end());
            i += 1;
        }
        blocks.push(Block::Paragraph(para_lines.join("\n")));
    }

    blocks
}

fn leading_space_count(line: &str) -> usize {
    line.bytes().take_while(|&b| b == b' ').count()
}

fn strip_up_to_3_spaces(line: &str) -> &str {
    let spaces = leading_space_count(line).min(3);
    &line[spaces..]
}

fn parse_fence_open(line: &str) -> Option<(char, usize, String)> {
    let trimmed = strip_up_to_3_spaces(line);
    let fence_char = if trimmed.starts_with("```") {
        '`'
    } else if trimmed.starts_with("~~~") {
        '~'
    } else {
        return None;
    };
    let fence_len = trimmed.chars().take_while(|&c| c == fence_char).count();
    let rest = trimmed[fence_len..].trim();
    // Single-line ```inline``` is not a fenced code block.
    if fence_char == '`' && rest.contains('`') {
        return None;
    }
    let lang = rest.split_whitespace().next().unwrap_or("").to_string();
    Some((fence_char, fence_len, lang))
}

fn is_fence_close(line: &str, fence_char: char, min_len: usize) -> bool {
    let trimmed = strip_up_to_3_spaces(line);
    let count = trimmed.chars().take_while(|&c| c == fence_char).count();
    count >= min_len && trimmed[count * fence_char.len_utf8()..].trim().is_empty()
}

fn parse_heading(line: &str) -> Option<(u8, String)> {
    let trimmed = strip_up_to_3_spaces(line);
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let mut text = rest.trim();
    // Strip optional closing `#` sequence preceded by whitespace.
    let without_trailing = text.trim_end_matches('#');
    if without_trailing.len() < text.len()
        && (without_trailing.is_empty() || without_trailing.ends_with([' ', '\t']))
    {
        text = without_trailing.trim_end();
    }
    Some((hashes as u8, text.to_string()))
}

fn is_horizontal_rule(line: &str) -> bool {
    let trimmed = strip_up_to_3_spaces(line).trim();
    let mut marker: Option<char> = None;
    let mut count = 0usize;
    for ch in trimmed.chars() {
        if ch == ' ' || ch == '\t' {
            continue;
        }
        if matches!(ch, '-' | '*' | '_') {
            match marker {
                None => {
                    marker = Some(ch);
                    count += 1;
                }
                Some(m) if m == ch => count += 1,
                Some(_) => return false,
            }
        } else {
            return false;
        }
    }
    count >= 3
}

fn is_blockquote_line(line: &str) -> bool {
    strip_up_to_3_spaces(line).starts_with('>')
}

fn strip_blockquote_prefix(line: &str) -> &str {
    let trimmed = strip_up_to_3_spaces(line);
    let after = &trimmed[1..];
    after.strip_prefix(' ').unwrap_or(after)
}

fn parse_list_item(line: &str) -> Option<ListItem> {
    let spaces = leading_space_count(line);
    let indent = spaces / 2;
    let rest = &line[spaces..];

    if let Some(body) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("• "))
    {
        return Some(ListItem {
            ordered: false,
            number: 0,
            indent,
            text: body.trim_end().to_string(),
        });
    }

    let digit_count = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_count > 0 && digit_count <= 9 {
        let after_digits = &rest[digit_count..];
        if let Some(body) = after_digits
            .strip_prefix(". ")
            .or_else(|| after_digits.strip_prefix(") "))
        {
            let number = rest[..digit_count].parse::<usize>().unwrap_or(1);
            return Some(ListItem {
                ordered: true,
                number,
                indent,
                text: body.trim_end().to_string(),
            });
        }
    }

    None
}

/// Parses inline Markdown spans (`**bold**`, `*italic*`, `` `code` ``, `~~strike~~`, `[label](url)`).
///
/// Unclosed delimiters during streaming are preserved literally so no text is
/// dropped and parsing never panics.
pub fn parse_inline(text: &str) -> Vec<InlineSpan> {
    parse_inline_inner(text, 0)
}

fn parse_inline_inner(input: &str, depth: usize) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut plain = String::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // 1. Backslash escape for ASCII punctuation.
        if bytes[i] == b'\\' && i + 1 < bytes.len() && is_escapable_punct(bytes[i + 1]) {
            plain.push(bytes[i + 1] as char);
            i += 2;
            continue;
        }

        // 2. Inline code (`...` or ``...``).
        if bytes[i] == b'`' {
            let tick_len = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if let Some(close_pos) = find_closing_backticks(input, i + tick_len, tick_len) {
                flush_plain(&mut plain, &mut spans);
                let mut code = &input[i + tick_len..close_pos];
                if code.len() >= 2
                    && code.starts_with(' ')
                    && code.ends_with(' ')
                    && code.bytes().any(|b| b != b' ')
                {
                    code = &code[1..code.len() - 1];
                }
                spans.push(InlineSpan::Code(code.to_string()));
                i = close_pos + tick_len;
                continue;
            }
            // Unclosed backtick(s): preserve literally while streaming.
            for _ in 0..tick_len {
                plain.push('`');
            }
            i += tick_len;
            continue;
        }

        // 3. Link `[label](url)`.
        if bytes[i] == b'[' {
            if let Some((label, url, end_idx)) = parse_link_at(input, i) {
                flush_plain(&mut plain, &mut spans);
                spans.push(InlineSpan::Link { label, url });
                i = end_idx;
                continue;
            }
            plain.push('[');
            i += 1;
            continue;
        }

        // 4. Strikethrough `~~...~~`.
        if depth < MAX_INLINE_DEPTH && input[i..].starts_with("~~") {
            if let Some(close_pos) = find_closing_marker(input, i + 2, "~~", false) {
                let inner = &input[i + 2..close_pos];
                if !inner.trim().is_empty() {
                    flush_plain(&mut plain, &mut spans);
                    spans.push(InlineSpan::Styled {
                        bold: false,
                        italic: false,
                        strikethrough: true,
                        children: parse_inline_inner(inner, depth + 1),
                    });
                    i = close_pos + 2;
                    continue;
                }
            }
            plain.push_str("~~");
            i += 2;
            continue;
        }

        // 5. Bold / italic (`***`, `**`, `*`, `___`, `__`, `_`).
        if depth < MAX_INLINE_DEPTH && (bytes[i] == b'*' || bytes[i] == b'_') {
            let marker_byte = bytes[i];
            let is_underscore = marker_byte == b'_';
            let prev_char = input[..i].chars().next_back();
            let run_len = bytes[i..].iter().take_while(|&&b| b == marker_byte).count();

            // Underscore emphasis must not split snake_case identifiers like `project_get_summary`.
            let boundary_ok = !is_underscore || !prev_char.is_some_and(char::is_alphanumeric);

            if boundary_ok && run_len >= 1 {
                let try_lengths: &[usize] = match run_len {
                    1 => &[1],
                    2 => &[2, 1],
                    _ => &[3, 2, 1],
                };
                let mut matched = None;
                for &len in try_lengths {
                    let delim = &input[i..i + len];
                    let after_open = input[i + len..].chars().next();
                    if after_open.is_none_or(char::is_whitespace) {
                        continue;
                    }
                    if let Some(close_pos) =
                        find_closing_marker(input, i + len, delim, is_underscore)
                    {
                        let inner = &input[i + len..close_pos];
                        if !inner.is_empty()
                            && !inner.chars().next_back().is_some_and(char::is_whitespace)
                        {
                            matched = Some((len, close_pos));
                            break;
                        }
                    }
                }

                if let Some((len, close_pos)) = matched {
                    flush_plain(&mut plain, &mut spans);
                    let inner = &input[i + len..close_pos];
                    spans.push(InlineSpan::Styled {
                        bold: len >= 2,
                        italic: len == 1 || len == 3,
                        strikethrough: false,
                        children: parse_inline_inner(inner, depth + 1),
                    });
                    i = close_pos + len;
                    continue;
                }
            }

            // No matching closing delimiter (or snake_case underscore): preserve literally.
            let ch = marker_byte as char;
            plain.push(ch);
            i += 1;
            continue;
        }

        // 6. Normal UTF-8 character.
        let ch = input[i..].chars().next().expect("valid UTF-8 char");
        plain.push(ch);
        i += ch.len_utf8();
    }

    flush_plain(&mut plain, &mut spans);
    spans
}

fn flush_plain(plain: &mut String, spans: &mut Vec<InlineSpan>) {
    if !plain.is_empty() {
        spans.push(InlineSpan::Text(std::mem::take(plain)));
    }
}

fn is_escapable_punct(b: u8) -> bool {
    matches!(
        b,
        b'\\'
            | b'`'
            | b'*'
            | b'_'
            | b'{'
            | b'}'
            | b'['
            | b']'
            | b'('
            | b')'
            | b'#'
            | b'+'
            | b'-'
            | b'.'
            | b'!'
            | b'~'
    )
}

fn find_closing_backticks(input: &str, start: usize, tick_len: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if run == tick_len {
                return Some(i);
            }
            i += run;
        } else {
            i += input[i..].chars().next()?.len_utf8();
        }
    }
    None
}

fn find_closing_marker(
    input: &str,
    start: usize,
    delim: &str,
    is_underscore: bool,
) -> Option<usize> {
    let bytes = input.as_bytes();
    let dlen = delim.len();
    let mut i = start;
    while i + dlen <= bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        // Skip inline code spans so delimiters inside `code` don't break outer emphasis.
        if bytes[i] == b'`' {
            let tick_len = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            if let Some(close) = find_closing_backticks(input, i + tick_len, tick_len) {
                i = close + tick_len;
                continue;
            }
        }
        if input[i..].starts_with(delim) {
            let before = input[..i].chars().next_back();
            let after = input[i + dlen..].chars().next();
            let prev_ok = !before.is_some_and(char::is_whitespace);
            let after_ok = !is_underscore || !after.is_some_and(char::is_alphanumeric);
            if prev_ok && after_ok {
                return Some(i);
            }
        }
        i += input[i..].chars().next()?.len_utf8();
    }
    None
}

fn parse_link_at(input: &str, start: usize) -> Option<(String, String, usize)> {
    let bytes = input.as_bytes();
    let mut i = start + 1;
    let mut bracket_depth = 1usize;

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == b'[' {
            bracket_depth += 1;
        } else if bytes[i] == b']' {
            bracket_depth -= 1;
            if bracket_depth == 0 {
                break;
            }
        }
        i += input[i..].chars().next()?.len_utf8();
    }
    if bracket_depth != 0 {
        return None;
    }

    let label = input[start + 1..i].to_string();
    if bytes.get(i + 1) != Some(&b'(') {
        return None;
    }
    let url_start = i + 2;
    let mut j = url_start;
    let mut paren_depth = 1usize;
    while j < bytes.len() {
        if bytes[j] == b'\\' && j + 1 < bytes.len() {
            j += 2;
            continue;
        }
        if bytes[j] == b'(' {
            paren_depth += 1;
        } else if bytes[j] == b')' {
            paren_depth -= 1;
            if paren_depth == 0 {
                let url = input[url_start..j].trim().to_string();
                if label.is_empty() && url.is_empty() {
                    return None;
                }
                return Some((label, url, j + 1));
            }
        }
        j += input[j..].chars().next()?.len_utf8();
    }
    None
}

fn show_blocks(ui: &mut Ui, blocks: &[Block], depth: usize) {
    for (idx, block) in blocks.iter().enumerate() {
        if idx > 0 {
            let gap = match block {
                Block::Heading { .. } => 6.0,
                _ => 4.0,
            };
            ui.add_space(gap);
        }

        match block {
            Block::Heading { level, text } => show_heading(ui, *level, text),
            Block::Paragraph(text) => show_paragraph(ui, text),
            Block::CodeBlock { lang, code } => show_code_block(ui, idx, lang, code),
            Block::Blockquote(inner) => show_blockquote(ui, inner, depth),
            Block::List(items) => show_list(ui, items),
            Block::HorizontalRule => show_horizontal_rule(ui),
        }
    }
}

fn show_heading(ui: &mut Ui, level: u8, text: &str) {
    let (size, color) = match level {
        1 => (16.5, palette::N9),
        2 => (14.5, palette::N9),
        3 => (13.2, palette::N9),
        _ => (BODY_FONT_SIZE, palette::N8),
    };
    let style = InlineStyle {
        font_size: size,
        bold: true,
        italic: false,
        strikethrough: false,
        color,
    };
    render_inline_label(ui, text, style);
}

fn show_paragraph(ui: &mut Ui, text: &str) {
    let style = InlineStyle {
        font_size: BODY_FONT_SIZE,
        bold: false,
        italic: false,
        strikethrough: false,
        color: palette::N9,
    };
    render_inline_label(ui, text, style);
}

fn show_list(ui: &mut Ui, items: &[ListItem]) {
    let style = InlineStyle {
        font_size: BODY_FONT_SIZE,
        bold: false,
        italic: false,
        strikethrough: false,
        color: palette::N9,
    };
    let row_height = ui.fonts_mut(|f| f.row_height(&font_ui(BODY_FONT_SIZE)));

    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            ui.add_space(2.0);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if item.indent > 0 {
                ui.add_space((item.indent.min(4) as f32) * 14.0);
            }
            let (marker, marker_color, marker_w) = if item.ordered {
                let s = format!("{}.", item.number);
                let w = (s.len() as f32 * 7.5).max(18.0);
                (s, palette::N7, w)
            } else {
                ("•".to_string(), palette::A400, 12.0)
            };
            ui.add_sized(
                [marker_w, row_height],
                egui::Label::new(
                    RichText::new(marker)
                        .font(font_ui_medium(BODY_FONT_SIZE))
                        .color(marker_color),
                )
                .selectable(false),
            );
            ui.vertical(|ui| {
                let remain_w = ui.available_width().max(1.0);
                ui.set_max_width(remain_w);
                render_inline_label(ui, &item.text, style);
            });
        });
    }
}

fn show_blockquote(ui: &mut Ui, inner: &[Block], depth: usize) {
    let tint = palette::N1.lerp_to_gamma(palette::A500, 0.08);
    let frame_resp = Frame::new()
        .fill(tint)
        .corner_radius(CornerRadius::same(radius::CONTROL))
        .inner_margin(Margin {
            left: 11,
            right: 8,
            top: 6,
            bottom: 6,
        })
        .show(ui, |ui| {
            let inner_w = ui.available_width().max(1.0);
            ui.set_min_width(inner_w);
            ui.set_max_width(inner_w);
            show_blocks(ui, inner, depth + 1);
        });

    let rect = frame_resp.response.rect;
    let bar_rect = Rect::from_min_max(
        rect.left_top(),
        egui::pos2((rect.left() + 3.0).min(rect.right()), rect.bottom()),
    );
    ui.painter().rect_filled(
        bar_rect,
        CornerRadius {
            nw: radius::CONTROL,
            sw: radius::CONTROL,
            ne: 0,
            se: 0,
        },
        palette::A500,
    );
}

fn show_horizontal_rule(ui: &mut Ui) {
    let avail_w = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 9.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, palette::N4),
    );
}

fn show_code_block(ui: &mut Ui, block_idx: usize, lang: &str, code: &str) {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    block_idx.hash(&mut hasher);
    lang.hash(&mut hasher);
    let base_id = ui.next_auto_id().with(("md_code", hasher.finish()));

    Frame::new()
        .fill(palette::N0)
        .stroke(Stroke::new(1.0, palette::N4))
        .corner_radius(CornerRadius::same(radius::CONTROL))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let inner_w = ui.available_width().max(1.0);
            ui.set_min_width(inner_w);
            ui.set_max_width(inner_w);

            ui.horizontal(|ui| {
                if !lang.is_empty() {
                    ui.label(RichText::new(lang).font(font_data(10.0)).color(palette::N7));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let copy_id = base_id.with("copy_at");
                    let now = ui.input(|i| i.time);
                    let copied_at: Option<f64> = ui.ctx().data(|d| d.get_temp(copy_id));
                    let recently_copied = copied_at.is_some_and(|t| now - t < 1.5);
                    let label = if recently_copied { "Copied" } else { "Copy" };
                    if compact_copy_button(ui, label, recently_copied)
                        .on_hover_text("Copy code")
                        .clicked()
                    {
                        ui.ctx().copy_text(code.to_string());
                        ui.ctx().data_mut(|d| d.insert_temp(copy_id, now));
                    }
                });
            });

            ui.add_space(4.0);
            ScrollArea::horizontal()
                .id_salt(base_id.with("scroll"))
                .max_width(inner_w)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(code).font(font_data(11.5)).color(palette::N8),
                        )
                        .selectable(true)
                        .extend(),
                    );
                });
        });
}

fn compact_copy_button(ui: &mut Ui, label: &str, active: bool) -> Response {
    let font = font_ui_medium(10.5);
    let galley = ui.fonts_mut(|f| {
        f.layout_no_wrap(
            label.to_string(),
            font.clone(),
            if active { palette::A200 } else { palette::N8 },
        )
    });
    let pad = Vec2::new(7.0, 2.5);
    let size = Vec2::new(
        galley.size().x + pad.x * 2.0,
        (galley.size().y + pad.y * 2.0).max(18.0),
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let (bg, border, fg) = if active {
        (palette::A800, palette::A500, palette::A200)
    } else if response.is_pointer_button_down_on() {
        (palette::A700, palette::A500, palette::A200)
    } else if response.hovered() {
        (palette::N4, palette::N6, palette::N9)
    } else {
        (palette::N2, palette::N4, palette::N7)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(radius::CONTROL),
        bg,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let text_pos = egui::pos2(
        rect.center().x - galley.size().x * 0.5,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, fg);
    response
}

fn render_inline_label(ui: &mut Ui, text: &str, base_style: InlineStyle) {
    let spans = parse_inline(text);
    let (job, links) = build_layout_job(&spans, base_style);
    let response = ui.add(egui::Label::new(job).selectable(true).wrap());
    if !links.is_empty() {
        let tooltip = if links.len() == 1 {
            links[0].1.clone()
        } else {
            links
                .iter()
                .map(|(label, url)| format!("{label}: {url}"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        response.on_hover_text(tooltip);
    }
}

fn build_layout_job(
    spans: &[InlineSpan],
    base_style: InlineStyle,
) -> (LayoutJob, Vec<(String, String)>) {
    let mut job = LayoutJob::default();
    let mut links = Vec::new();
    append_spans(&mut job, spans, base_style, &mut links);
    if job.text.is_empty() {
        job.append("", 0.0, text_format_for(base_style));
    }
    (job, links)
}

fn append_spans(
    job: &mut LayoutJob,
    spans: &[InlineSpan],
    style: InlineStyle,
    links: &mut Vec<(String, String)>,
) {
    for span in spans {
        match span {
            InlineSpan::Text(t) => {
                job.append(t, 0.0, text_format_for(style));
            }
            InlineSpan::Code(code) => {
                let mut fmt = TextFormat {
                    font_id: font_data(style.font_size * 0.92),
                    color: palette::A200,
                    background: palette::N0,
                    expand_bg: 1.5,
                    ..Default::default()
                };
                if style.strikethrough {
                    fmt.strikethrough = Stroke::new(1.0, palette::A200);
                }
                job.append(code, 0.0, fmt);
            }
            InlineSpan::Link { label, url } => {
                let display = if label.is_empty() { url } else { label };
                links.push((display.clone(), url.clone()));
                let fmt = TextFormat {
                    font_id: if style.bold {
                        font_ui_semibold(style.font_size)
                    } else {
                        font_ui(style.font_size)
                    },
                    color: palette::A500,
                    italics: style.italic,
                    underline: Stroke::new(1.0, palette::A500),
                    ..Default::default()
                };
                job.append(display, 0.0, fmt);
            }
            InlineSpan::Styled {
                bold,
                italic,
                strikethrough,
                children,
            } => {
                let child_style = InlineStyle {
                    font_size: style.font_size,
                    bold: style.bold || *bold,
                    italic: style.italic || *italic,
                    strikethrough: style.strikethrough || *strikethrough,
                    color: if *strikethrough {
                        palette::N7
                    } else {
                        style.color
                    },
                };
                append_spans(job, children, child_style, links);
            }
        }
    }
}

fn text_format_for(style: InlineStyle) -> TextFormat {
    let font_id = if style.bold {
        font_ui_semibold(style.font_size)
    } else {
        font_ui(style.font_size)
    };
    TextFormat {
        font_id,
        color: style.color,
        italics: style.italic,
        strikethrough: if style.strikethrough {
            Stroke::new(1.0, style.color)
        } else {
            Stroke::NONE
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_rules_lists_blockquotes_and_code_blocks() {
        let md = "\
# Main Title
## Subtitle
### Section

Intro paragraph with text.

- First bullet
* Second bullet
• Third bullet
  1. Nested ordered
  2. Second nested

> Quoted line
> Second quote line

---

```rust
fn main() {
    println!(\"hi\");
}
```";

        let blocks = parse_blocks(md);
        assert_eq!(
            blocks,
            vec![
                Block::Heading {
                    level: 1,
                    text: "Main Title".into()
                },
                Block::Heading {
                    level: 2,
                    text: "Subtitle".into()
                },
                Block::Heading {
                    level: 3,
                    text: "Section".into()
                },
                Block::Paragraph("Intro paragraph with text.".into()),
                Block::List(vec![
                    ListItem {
                        ordered: false,
                        number: 0,
                        indent: 0,
                        text: "First bullet".into(),
                    },
                    ListItem {
                        ordered: false,
                        number: 0,
                        indent: 0,
                        text: "Second bullet".into(),
                    },
                    ListItem {
                        ordered: false,
                        number: 0,
                        indent: 0,
                        text: "Third bullet".into(),
                    },
                    ListItem {
                        ordered: true,
                        number: 1,
                        indent: 1,
                        text: "Nested ordered".into(),
                    },
                    ListItem {
                        ordered: true,
                        number: 2,
                        indent: 1,
                        text: "Second nested".into(),
                    },
                ]),
                Block::Blockquote(vec![Block::Paragraph(
                    "Quoted line\nSecond quote line".into()
                )]),
                Block::HorizontalRule,
                Block::CodeBlock {
                    lang: "rust".into(),
                    code: "fn main() {\n    println!(\"hi\");\n}".into(),
                },
            ]
        );
    }

    #[test]
    fn parses_inline_formatting_links_and_preserves_snake_case() {
        let spans = parse_inline(
            "Use **bold**, *italic*, ***both***, `code_span`, ~~old~~, [docs](https://example.com) and call_mcp_tool.",
        );

        assert_eq!(
            spans,
            vec![
                InlineSpan::Text("Use ".into()),
                InlineSpan::Styled {
                    bold: true,
                    italic: false,
                    strikethrough: false,
                    children: vec![InlineSpan::Text("bold".into())],
                },
                InlineSpan::Text(", ".into()),
                InlineSpan::Styled {
                    bold: false,
                    italic: true,
                    strikethrough: false,
                    children: vec![InlineSpan::Text("italic".into())],
                },
                InlineSpan::Text(", ".into()),
                InlineSpan::Styled {
                    bold: true,
                    italic: true,
                    strikethrough: false,
                    children: vec![InlineSpan::Text("both".into())],
                },
                InlineSpan::Text(", ".into()),
                InlineSpan::Code("code_span".into()),
                InlineSpan::Text(", ".into()),
                InlineSpan::Styled {
                    bold: false,
                    italic: false,
                    strikethrough: true,
                    children: vec![InlineSpan::Text("old".into())],
                },
                InlineSpan::Text(", ".into()),
                InlineSpan::Link {
                    label: "docs".into(),
                    url: "https://example.com".into(),
                },
                InlineSpan::Text(" and call_mcp_tool.".into()),
            ]
        );
    }

    #[test]
    fn streaming_unclosed_markers_and_fences_never_drop_text_or_panic() {
        let inline_cases = [
            "Hello **unclosed bold",
            "Hello *unclosed italic",
            "Hello ***unclosed both",
            "Inline `unclosed code",
            "Broken [link](https://example.com",
            "Math 2 * 3 = 6 and ~~unclosed",
        ];

        for case in inline_cases {
            let spans = parse_inline(case);
            let flattened = flatten_spans(&spans);
            assert_eq!(flattened, case, "text dropped for {case:?}");
        }

        let streaming_fence = "Here is code:\n```rust\nlet x = 42;\nprintln!(\"{x}\");";
        let blocks = parse_blocks(streaming_fence);
        assert_eq!(
            blocks,
            vec![
                Block::Paragraph("Here is code:".into()),
                Block::CodeBlock {
                    lang: "rust".into(),
                    code: "let x = 42;\nprintln!(\"{x}\");".into(),
                },
            ]
        );
    }

    fn flatten_spans(spans: &[InlineSpan]) -> String {
        let mut out = String::new();
        for span in spans {
            match span {
                InlineSpan::Text(t) | InlineSpan::Code(t) => out.push_str(t),
                InlineSpan::Link { label, url } => {
                    out.push('[');
                    out.push_str(label);
                    out.push_str("](");
                    out.push_str(url);
                    out.push(')');
                }
                InlineSpan::Styled { children, .. } => out.push_str(&flatten_spans(children)),
            }
        }
        out
    }

    #[test]
    fn headless_egui_rendering_keeps_window_width_bounded() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);

        let long_code_line =
            "let very_long_identifier_without_spaces = ".to_string() + &"a_b_c_d_".repeat(40) + ";";
        let sample = format!(
            "\
# Mixing Notes
## EQ & Dynamics

Try **gentle low-cut** at *80 Hz*, ***punchy compression***, `high_pass_filter()`, ~~mud~~, and [reference](https://klyntone.audio/docs).

- Cut sub-rumble around 30 Hz
- Boost air shelf at 10 kHz
  1. Check mono compatibility
  2. A/B loudness matched

> Keep headroom around -6 dBFS before the master bus.

***

```rust
{long_code_line}
```

UnbrokenTokenWithoutSpaces: {}",
            "X".repeat(240)
        );

        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                Vec2::new(1280.0, 800.0),
            )),
            ..Default::default()
        };

        let mut widths = Vec::new();
        for _ in 0..6 {
            let mut out = ctx.run_ui(raw.clone(), |ui| {
                egui::Window::new("md_test_window")
                    .id(egui::Id::unique("md_test_window"))
                    .default_size(Vec2::new(360.0, 480.0))
                    .max_width(360.0)
                    .show(ui.ctx(), |ui| {
                        ui.set_max_width(ui.available_width());
                        show_markdown(ui, &sample);
                    });
            });
            out.textures_delta.clear();
            let rect = ctx
                .memory(|m| m.area_rect(egui::Id::unique("md_test_window")))
                .expect("window area rect");
            widths.push(rect.width());
        }

        let settled = widths[2];
        for (i, w) in widths.iter().enumerate().skip(2) {
            assert!(
                (*w - settled).abs() < 0.5,
                "markdown window width drifted on frame {i}: {widths:?}"
            );
        }
        assert!(
            settled <= 380.0,
            "markdown window expanded beyond bound: {settled} ({widths:?})"
        );
    }

    #[test]
    fn agent_panel_floating_window_with_rich_markdown_never_grows() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let icons = crate::icons::IconSet::load(&ctx);
        let mut state = crate::agent_panel::AgentPanelState::default();
        state.live_connected = true;
        state.begin_user_turn("Show mixing checklist".to_string());
        state.on_turn_started("turn-md".to_string());
        state.on_text_delta(&format!(
            "\
# Mix Checklist
- Check **kick** and *bass* phase with `corr_meter`
- Trim ~~muddy~~ 250 Hz resonances
> Keep peaks below -3 dBFS.

---

```rust
let long_chain = \"{}\";
```",
            "eq_comp_lim_".repeat(30)
        ));
        state.on_turn_completed("turn-md", false);

        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                Vec2::new(1280.0, 800.0),
            )),
            ..Default::default()
        };

        let mut widths = Vec::new();
        for _ in 0..8 {
            let mut out = ctx.run_ui(raw.clone(), |ui| {
                let _ = crate::agent_panel::AgentPanel::show_window(ui.ctx(), &mut state, &icons);
            });
            out.textures_delta.clear();
            let rect = ctx
                .memory(|m| m.area_rect(egui::Id::unique("klyntone_agent_window")))
                .expect("window area rect");
            widths.push(rect.width());
        }

        let settled = widths[2];
        for (i, w) in widths.iter().enumerate().skip(2) {
            assert!(
                (*w - settled).abs() < 0.5,
                "agent window width drifted on frame {i}: {widths:?}"
            );
        }
        assert!(
            settled <= 720.0,
            "agent window unexpectedly expanded to {settled} ({widths:?})"
        );
    }
}
