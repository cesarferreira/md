//! GPUI Markdown preview renderer backed by `md::document::Document`.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, FontWeight, InteractiveElement as _, IntoElement, ObjectFit,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, div, img, prelude::FluentBuilder as _, px, relative,
};
use md::document::{
    AlertKind, Align, Block, Document, ImageRef, ImageWidth, Inline, Item, Section, plain,
};
use md::nav::{Nav, percent_decode, resolve_link};

use super::theme::Palette;

pub type LinkHandler = Rc<dyn Fn(Nav, &mut Window, &mut App)>;

/// Resolve a Markdown image destination relative to `base_dir` if it points to a local file.
pub fn resolve_local_image(dest: &str, base_dir: &Path) -> Option<PathBuf> {
    let trimmed = dest.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return None;
    }
    let decoded = percent_decode(trimmed);
    let path = PathBuf::from(decoded);
    let full = if path.is_absolute() {
        path
    } else {
        base_dir.join(path)
    };
    full.is_file().then_some(full)
}

pub fn render_document(
    doc: &Document,
    base_dir: &Path,
    palette: Palette,
    on_link: LinkHandler,
) -> AnyElement {
    let mut column = div().flex().flex_col().gap(px(16.)).w_full();
    for (idx, section) in doc.blocks.iter().enumerate() {
        if let Some(el) = render_section(section, idx, base_dir, palette, &on_link) {
            column = column.child(el);
        }
    }
    column.into_any_element()
}

fn render_section(
    section: &Section,
    idx: usize,
    base_dir: &Path,
    palette: Palette,
    on_link: &LinkHandler,
) -> Option<AnyElement> {
    match &section.block {
        Block::FrontMatter(_) => None,
        Block::Heading { level, inlines } => {
            let (size, weight, top_pad) = match level {
                1 => (px(32.), FontWeight::BOLD, px(4.)),
                2 => (px(23.), FontWeight::SEMIBOLD, px(10.)),
                3 => (px(18.5), FontWeight::SEMIBOLD, px(8.)),
                4 => (px(16.5), FontWeight::SEMIBOLD, px(6.)),
                _ => (px(15.), FontWeight::SEMIBOLD, px(4.)),
            };
            Some(
                div()
                    .pt(top_pad)
                    .text_size(size)
                    .line_height(relative(1.25))
                    .font_weight(weight)
                    .text_color(palette.text_primary)
                    .child(render_inlines(
                        inlines, idx, base_dir, palette, on_link, false,
                    ))
                    .into_any_element(),
            )
        }
        Block::Paragraph(inlines) => Some(
            div()
                .text_size(px(16.))
                .line_height(relative(1.65))
                .text_color(palette.text_primary)
                .child(render_inlines(
                    inlines, idx, base_dir, palette, on_link, false,
                ))
                .into_any_element(),
        ),
        Block::Center(sections) => {
            let mut inner = div().flex().flex_col().items_center().gap(px(12.)).w_full();
            for (sub_idx, sub) in sections.iter().enumerate() {
                if let Some(el) =
                    render_section(sub, idx * 100 + sub_idx + 1, base_dir, palette, on_link)
                {
                    inner = inner.child(el);
                }
            }
            Some(inner.into_any_element())
        }
        Block::Quote(sections) => {
            let mut inner = div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .pl(px(16.))
                .py(px(2.))
                .border_l(px(3.))
                .border_color(palette.accent_muted)
                .text_color(palette.text_secondary);
            for (sub_idx, sub) in sections.iter().enumerate() {
                if let Some(el) =
                    render_quote_section(sub, idx * 100 + sub_idx + 1, base_dir, palette, on_link)
                {
                    inner = inner.child(el);
                }
            }
            Some(inner.into_any_element())
        }
        Block::Alert {
            kind,
            title,
            blocks,
        } => {
            let accent = match kind {
                AlertKind::Note | AlertKind::Tip => palette.accent,
                AlertKind::Important => palette.accent_muted,
                AlertKind::Warning => palette.warning_text,
                AlertKind::Caution => palette.danger_text,
            };
            let mut inner = div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(12.))
                .rounded(px(8.))
                .bg(palette.surface_subtle)
                .border_l(px(3.))
                .border_color(accent)
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(accent)
                        .child(title.clone()),
                );
            for (sub_idx, sub) in blocks.iter().enumerate() {
                if let Some(el) =
                    render_section(sub, idx * 100 + sub_idx + 1, base_dir, palette, on_link)
                {
                    inner = inner.child(el);
                }
            }
            Some(inner.into_any_element())
        }
        Block::List {
            ordered,
            start,
            items,
        } => {
            let mut list_col = div().flex().flex_col().gap(px(10.)).w_full();
            for (item_idx, item) in items.iter().enumerate() {
                list_col = list_col.child(render_list_item(
                    item,
                    *ordered,
                    *start + item_idx,
                    idx * 100 + item_idx,
                    base_dir,
                    palette,
                    on_link,
                ));
            }
            Some(list_col.into_any_element())
        }
        Block::Code { lang, literal } => {
            let clean_code = literal.trim_end_matches('\n').to_owned();
            let mut box_el = div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(14.))
                .rounded(px(8.))
                .bg(palette.code_bg)
                .border_1()
                .border_color(palette.border_subtle);
            if !lang.is_empty() {
                box_el = box_el.child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_muted)
                        .child(lang.clone()),
                );
            }
            box_el = box_el.child(
                div()
                    .text_size(px(13.5))
                    .line_height(relative(1.55))
                    .text_color(palette.text_primary)
                    .child(clean_code),
            );
            Some(box_el.into_any_element())
        }
        Block::Table {
            aligns,
            header,
            rows,
        } => Some(render_table(
            aligns, header, rows, idx, base_dir, palette, on_link,
        )),
        Block::Rule => Some(
            div()
                .my(px(8.))
                .h(px(1.))
                .w_full()
                .bg(palette.border_subtle)
                .into_any_element(),
        ),
        Block::Images(images) => {
            let mut row = div().flex().flex_wrap().gap(px(12.)).items_center();
            for (img_idx, image_ref) in images.iter().enumerate() {
                row = row.child(render_image_ref(
                    image_ref,
                    idx * 100 + img_idx,
                    base_dir,
                    palette,
                    on_link,
                ));
            }
            Some(row.into_any_element())
        }
        Block::Details {
            summary, blocks, ..
        } => {
            let mut card = div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .p(px(12.))
                .rounded(px(8.))
                .bg(palette.surface_subtle)
                .border_1()
                .border_color(palette.border_subtle)
                .child(
                    div()
                        .text_size(px(14.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .child(render_inlines(
                            summary, idx, base_dir, palette, on_link, false,
                        )),
                );
            for (sub_idx, sub) in blocks.iter().enumerate() {
                if let Some(el) =
                    render_section(sub, idx * 100 + sub_idx + 1, base_dir, palette, on_link)
                {
                    card = card.child(el);
                }
            }
            Some(card.into_any_element())
        }
        Block::Footnote { name, blocks } => {
            let mut row = div()
                .flex()
                .gap(px(8.))
                .pt(px(6.))
                .border_t_1()
                .border_color(palette.border_subtle)
                .text_size(px(13.5))
                .text_color(palette.text_secondary)
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("[{name}]")),
                );
            let mut col = div().flex().flex_col().gap(px(6.)).flex_1();
            for (sub_idx, sub) in blocks.iter().enumerate() {
                if let Some(el) =
                    render_section(sub, idx * 100 + sub_idx + 1, base_dir, palette, on_link)
                {
                    col = col.child(el);
                }
            }
            row = row.child(col);
            Some(row.into_any_element())
        }
    }
}

fn render_quote_section(
    section: &Section,
    idx: usize,
    base_dir: &Path,
    palette: Palette,
    on_link: &LinkHandler,
) -> Option<AnyElement> {
    match &section.block {
        Block::Paragraph(inlines) => Some(
            div()
                .text_size(px(16.))
                .line_height(relative(1.65))
                .italic()
                .text_color(palette.text_secondary)
                .child(render_inlines(
                    inlines, idx, base_dir, palette, on_link, true,
                ))
                .into_any_element(),
        ),
        _ => render_section(section, idx, base_dir, palette, on_link),
    }
}

fn render_list_item(
    item: &Item,
    ordered: bool,
    number: usize,
    idx: usize,
    base_dir: &Path,
    palette: Palette,
    on_link: &LinkHandler,
) -> AnyElement {
    // Task list checkbox (read-only in v0.1 per PRD).
    let marker = match item.checked {
        Some(true) => div()
            .mt(px(4.))
            .w(px(18.))
            .h(px(18.))
            .flex_none()
            .rounded(px(5.))
            .bg(palette.accent)
            .border_1()
            .border_color(palette.accent)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(11.))
            .font_weight(FontWeight::BOLD)
            .text_color(gpui_kit::rgb(0xffffff))
            .child("✓")
            .into_any_element(),
        Some(false) => div()
            .mt(px(4.))
            .w(px(18.))
            .h(px(18.))
            .flex_none()
            .rounded(px(5.))
            .bg(palette.editor_bg)
            .border_1()
            .border_color(palette.border)
            .into_any_element(),
        None if ordered => div()
            .w(px(22.))
            .flex_none()
            .text_size(px(15.5))
            .line_height(relative(1.65))
            .text_color(palette.text_muted)
            .child(format!("{number}."))
            .into_any_element(),
        None => div()
            .w(px(18.))
            .flex_none()
            .text_size(px(15.5))
            .line_height(relative(1.65))
            .text_color(palette.text_muted)
            .child("•")
            .into_any_element(),
    };

    let mut content = div().flex().flex_col().gap(px(6.)).flex_1().min_w_0();
    for (sub_idx, section) in item.blocks.iter().enumerate() {
        if let Some(el) =
            render_section(section, idx * 50 + sub_idx + 1, base_dir, palette, on_link)
        {
            content = content.child(el);
        }
    }

    div()
        .flex()
        .items_start()
        .gap(px(10.))
        .child(marker)
        .child(content)
        .into_any_element()
}

fn render_table(
    aligns: &[Align],
    header: &[Vec<Inline>],
    rows: &[Vec<Vec<Inline>>],
    idx: usize,
    base_dir: &Path,
    palette: Palette,
    on_link: &LinkHandler,
) -> AnyElement {
    let mut table = div()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(8.))
        .overflow_hidden()
        .border_1()
        .border_color(palette.border_subtle);

    if !header.is_empty() {
        let mut head_row = div()
            .flex()
            .w_full()
            .bg(palette.surface_subtle)
            .border_b_1()
            .border_color(palette.border);
        for (col_ix, cell) in header.iter().enumerate() {
            head_row = head_row.child(
                apply_align(
                    div()
                        .flex_1()
                        .px(px(12.))
                        .py(px(8.))
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary),
                    aligns.get(col_ix).copied().unwrap_or(Align::None),
                )
                .child(render_inlines(
                    cell,
                    idx * 200 + col_ix,
                    base_dir,
                    palette,
                    on_link,
                    false,
                )),
            );
        }
        table = table.child(head_row);
    }

    for (row_ix, row) in rows.iter().enumerate() {
        let mut row_el = div().flex().w_full().when(row_ix + 1 < rows.len(), |d| {
            d.border_b_1().border_color(palette.border_subtle)
        });
        for (col_ix, cell) in row.iter().enumerate() {
            row_el = row_el.child(
                apply_align(
                    div()
                        .flex_1()
                        .px(px(12.))
                        .py(px(8.))
                        .text_size(px(14.))
                        .text_color(palette.text_primary),
                    aligns.get(col_ix).copied().unwrap_or(Align::None),
                )
                .child(render_inlines(
                    cell,
                    idx * 500 + row_ix * 20 + col_ix,
                    base_dir,
                    palette,
                    on_link,
                    false,
                )),
            );
        }
        table = table.child(row_el);
    }

    table.into_any_element()
}

fn apply_align(el: gpui_kit::Div, align: Align) -> gpui_kit::Div {
    match align {
        Align::Center => el.flex().justify_center(),
        Align::Right => el.flex().justify_end(),
        Align::Left | Align::None => el,
    }
}

fn render_image_ref(
    image_ref: &ImageRef,
    idx: usize,
    base_dir: &Path,
    palette: Palette,
    on_link: &LinkHandler,
) -> AnyElement {
    let element = render_single_image(
        &image_ref.alt,
        &image_ref.dest,
        image_ref.width,
        idx,
        base_dir,
        palette,
    );
    if let Some(link_dest) = &image_ref.link
        && let Some(nav) = resolve_link(link_dest, base_dir)
    {
        let handler = on_link.clone();
        return div()
            .id(("preview-img-link", idx))
            .cursor_pointer()
            .on_click(move |_, window, cx| handler(nav.clone(), window, cx))
            .child(element)
            .into_any_element();
    }
    element
}

fn render_single_image(
    alt: &str,
    dest: &str,
    width: Option<ImageWidth>,
    idx: usize,
    base_dir: &Path,
    palette: Palette,
) -> AnyElement {
    if let Some(local_path) = resolve_local_image(dest, base_dir) {
        let mut image = img(local_path)
            .id(("preview-img", idx))
            .rounded(px(8.))
            .object_fit(ObjectFit::Contain);
        image = match width {
            Some(ImageWidth::Px(w)) => image.w(px(w.min(680.0))),
            Some(ImageWidth::Percent(pct)) => image.w(relative((pct / 100.0).clamp(0.1, 1.0))),
            None => image.max_w(px(680.)),
        };
        return image.into_any_element();
    }

    // Degrade gracefully to alt text or a placeholder card when the image is missing.
    let label = if !alt.trim().is_empty() {
        format!("Image: {alt} ({dest})")
    } else {
        format!("Missing image: {dest}")
    };
    div()
        .id(("preview-img-missing", idx))
        .px(px(12.))
        .py(px(8.))
        .rounded(px(6.))
        .bg(palette.surface_subtle)
        .border_1()
        .border_color(palette.border)
        .text_size(px(13.))
        .text_color(palette.text_secondary)
        .child(label)
        .into_any_element()
}

#[derive(Clone, Copy)]
struct InlineStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
}

fn render_inlines(
    inlines: &[Inline],
    idx: usize,
    base_dir: &Path,
    palette: Palette,
    on_link: &LinkHandler,
    default_italic: bool,
) -> AnyElement {
    // Fast path: single plain text run without links or inline images.
    if inlines.len() == 1
        && let Inline::Text(text) = &inlines[0]
    {
        return div().child(text.clone()).into_any_element();
    }

    let mut row = div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap_x(px(3.))
        .gap_y(px(2.));
    let base_style = InlineStyle {
        bold: false,
        italic: default_italic,
        strike: false,
        code: false,
    };
    let mut seq = 0usize;
    append_inline_tokens(
        inlines, base_style, None, idx, &mut seq, base_dir, palette, on_link, &mut row,
    );
    row.into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn append_inline_tokens(
    inlines: &[Inline],
    style: InlineStyle,
    link_dest: Option<&str>,
    block_idx: usize,
    seq: &mut usize,
    base_dir: &Path,
    palette: Palette,
    on_link: &LinkHandler,
    out: &mut gpui_kit::Div,
) {
    for inline in inlines {
        match inline {
            Inline::Text(text) => {
                for word in split_preserving_words(text) {
                    *seq += 1;
                    let token_id = block_idx * 10_000 + *seq;
                    out.extend([render_word(
                        &word, style, link_dest, token_id, base_dir, palette, on_link,
                    )]);
                }
            }
            Inline::Code(code) => {
                *seq += 1;
                let token_id = block_idx * 10_000 + *seq;
                let mut code_style = style;
                code_style.code = true;
                out.extend([render_word(
                    code, code_style, link_dest, token_id, base_dir, palette, on_link,
                )]);
            }
            Inline::SoftBreak => {}
            Inline::HardBreak => {
                out.extend([div().w_full().h(px(2.)).into_any_element()]);
            }
            Inline::Strong(children) => {
                let mut next = style;
                next.bold = true;
                append_inline_tokens(
                    children, next, link_dest, block_idx, seq, base_dir, palette, on_link, out,
                );
            }
            Inline::Emphasis(children) => {
                let mut next = style;
                next.italic = true;
                append_inline_tokens(
                    children, next, link_dest, block_idx, seq, base_dir, palette, on_link, out,
                );
            }
            Inline::Strike(children) => {
                let mut next = style;
                next.strike = true;
                append_inline_tokens(
                    children, next, link_dest, block_idx, seq, base_dir, palette, on_link, out,
                );
            }
            Inline::Link { dest, children } => {
                *seq += 1;
                let token_id = block_idx * 10_000 + *seq;
                let label = plain(children);
                out.extend([render_word(
                    &label,
                    style,
                    Some(dest.as_str()),
                    token_id,
                    base_dir,
                    palette,
                    on_link,
                )]);
            }
            Inline::Image { alt, dest, width } => {
                *seq += 1;
                let token_id = block_idx * 10_000 + *seq;
                out.extend([render_single_image(
                    alt, dest, *width, token_id, base_dir, palette,
                )]);
            }
        }
    }
}

fn split_preserving_words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn render_word(
    word: &str,
    style: InlineStyle,
    link_dest: Option<&str>,
    token_id: usize,
    base_dir: &Path,
    palette: Palette,
    on_link: &LinkHandler,
) -> AnyElement {
    let mut el = div().child(SharedString::from(word.to_owned()));
    if style.bold {
        el = el.font_weight(FontWeight::SEMIBOLD);
    }
    if style.italic {
        el = el.italic();
    }
    if style.strike {
        el = el.line_through();
    }
    if style.code {
        el = el
            .px(px(5.))
            .py(px(1.))
            .rounded(px(4.))
            .bg(palette.code_bg)
            .text_size(px(14.));
    }
    if let Some(dest) = link_dest {
        el = el.text_color(palette.accent).underline();
        if let Some(nav) = resolve_link(dest, base_dir) {
            let handler = on_link.clone();
            return el
                .id(("preview-link", token_id))
                .cursor_pointer()
                .on_click(move |_, window, cx| handler(nav.clone(), window, cx))
                .into_any_element();
        }
    }
    el.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_images_resolve_from_the_note_folder_and_remote_ones_do_not() {
        let dir = std::env::temp_dir().join(format!("marginalia-img-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("img")).unwrap();
        std::fs::write(dir.join("img/a b.png"), b"x").unwrap();
        assert_eq!(
            resolve_local_image("img/a%20b.png", &dir),
            Some(dir.join("img/a b.png"))
        );
        assert_eq!(resolve_local_image("img/missing.png", &dir), None);
        assert_eq!(resolve_local_image("https://example.com/a.png", &dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
