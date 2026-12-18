//! Rune rendering for the Markdown document shared with the terminal preview.

use std::collections::HashSet;
use std::ops::Range;
use std::path::Path;

use md::document::{AlertKind, Align, Block, ImageRef, ImageWidth, Inline, Section, plain, slug};
use rune::text::{Link, Span};
use rune::{
    Color, El, Image, InlineImage, Player, PlayerState, SurfaceFit, TextStyle, col, el, row, text,
};

use super::app::State;
use super::media::Media;
use super::theme::Palette;

const BODY: TextStyle = TextStyle::new(16.0, 400.0).lh(24.0);

pub(super) struct Preview<'a> {
    state: &'a State,
    base_dir: &'a Path,
    palette: Palette,
    width: f32,
    headings: HashSet<String>,
}

impl<'a> Preview<'a> {
    pub fn new(state: &'a State, palette: Palette, width: f32) -> Self {
        let base_dir = state
            .buffer
            .as_ref()
            .and_then(|b| b.path.parent())
            .unwrap_or(Path::new("."));
        Self {
            state,
            base_dir,
            palette,
            width,
            headings: HashSet::new(),
        }
    }

    pub fn render(mut self) -> El {
        self.sections(&self.state.preview.blocks, "")
    }

    fn sections(&mut self, sections: &[Section], parent: &str) -> El {
        col()
            .w_full()
            .gap(14.0)
            .children(sections.iter().enumerate().filter_map(|(index, section)| {
                let id = format!("{parent}-{index}");
                self.block(&section.block, &id)
            }))
    }

    fn block(&mut self, block: &Block, id: &str) -> Option<El> {
        let p = self.palette;
        let content = match block {
            Block::FrontMatter(_) => return None,
            Block::Heading { level, inlines } => {
                let size = match level {
                    1 => 32.0,
                    2 => 24.0,
                    3 => 20.0,
                    4 => 17.0,
                    _ => 16.0,
                };
                let mut heading = self
                    .inlines(inlines, TextStyle::new(size, 700.0), p.text_primary)
                    .role("heading")
                    .level(u32::from(*level))
                    .pt(4.0);
                let anchor = slug(&plain(inlines));
                if self.headings.insert(anchor.clone()) {
                    heading = heading.key(format!("heading-{anchor}"));
                }
                heading
            }
            Block::Paragraph(inlines) => self.inlines(inlines, BODY, p.text_primary),
            Block::Center(blocks) => col().w_full().center_y().child(self.sections(blocks, id)),
            Block::Quote(blocks) => self
                .callout(p.accent_muted)
                .child(self.sections(blocks, id)),
            Block::Alert {
                kind,
                title,
                blocks,
            } => {
                let accent = match kind {
                    AlertKind::Warning => p.warning_text,
                    AlertKind::Caution => p.danger_text,
                    _ => p.accent,
                };
                self.callout(accent)
                    .child(
                        text(title)
                            .font(TextStyle::new(15.0, 700.0))
                            .color(accent)
                            .wrap(),
                    )
                    .child(self.sections(blocks, id))
            }
            Block::List {
                ordered,
                start,
                items,
            } => col()
                .w_full()
                .gap(6.0)
                .role("list")
                .children(items.iter().enumerate().map(|(index, item)| {
                    let marker = match item.checked {
                        Some(true) => "☑".into(),
                        Some(false) => "☐".into(),
                        None if *ordered => format!("{}.", start.saturating_add(index)),
                        None => "•".into(),
                    };
                    row()
                        .w_full()
                        .gap(9.0)
                        .role("listitem")
                        .child(text(marker).font(BODY).color(p.text_secondary))
                        .child(
                            self.sections(&item.blocks, &format!("{id}-item-{index}"))
                                .min_w(0.0)
                                .grow(1.0),
                        )
                })),
            Block::Code { lang, literal } => {
                let mut code = col().radius(7.0).padding(12.0).gap(5.0).fill(p.code_bg);
                if !lang.is_empty() {
                    code = code.child(
                        text(lang)
                            .font(TextStyle::new(11.0, 600.0))
                            .color(p.text_muted),
                    );
                }
                code.child(
                    el().w_full().scroll_x().child(
                        text(literal.trim_end_matches('\n'))
                            .font(TextStyle::new(13.0, 400.0).mono().lh(19.0))
                            .color(p.text_primary)
                            .selectable(true),
                    ),
                )
            }
            Block::Table {
                aligns,
                header,
                rows,
            } => {
                let row_view = |cells: &[Vec<Inline>], heading: bool| {
                    row()
                        .w_full()
                        .role("row")
                        .fill(if heading {
                            p.surface_subtle
                        } else {
                            p.editor_bg
                        })
                        .border_sides([0.0, 0.0, 1.0, 0.0], p.border_subtle)
                        .children(cells.iter().enumerate().map(|(index, cell)| {
                            let alignment = match aligns.get(index) {
                                Some(Align::Center) => rune::Align::Center,
                                Some(Align::Right) => rune::Align::End,
                                _ => rune::Align::Start,
                            };
                            self.inlines(
                                cell,
                                TextStyle::new(13.0, if heading { 650.0 } else { 400.0 }),
                                p.text_primary,
                            )
                            .role(if heading { "columnheader" } else { "cell" })
                            .align(alignment)
                            .min_w(0.0)
                            .grow(1.0)
                            .px(9.0)
                            .py(7.0)
                        }))
                };
                col()
                    .w_full()
                    .role("table")
                    .border(1.0, p.border)
                    .radius(6.0)
                    .child(row_view(header, true))
                    .children(rows.iter().map(|cells| row_view(cells, false)))
            }
            Block::Rule => el().w_full().h(1.0).fill(p.border),
            Block::Images(images) => row()
                .w_full()
                .flex_wrap()
                .gap(10.0)
                .children(images.iter().map(|image| self.image(image))),
            Block::Details {
                summary,
                open,
                blocks,
            } => {
                let is_open = *open ^ self.state.details.contains(id);
                let key = id.to_owned();
                let details = self.callout(p.border).child(
                    row()
                        .key(format!("details{id}"))
                        .gap(8.0)
                        .center_y()
                        .role("button")
                        .label(plain(summary))
                        .expanded(is_open)
                        .focusable(true)
                        .on_press(move |s: &mut State| {
                            if !s.details.remove(&key) {
                                s.details.insert(key.clone());
                            }
                        })
                        .child(text(if is_open { "▾" } else { "▸" }).color(p.text_secondary))
                        .child(
                            self.inlines(summary, TextStyle::new(15.0, 600.0), p.text_primary)
                                .grow(1.0)
                                .min_w(0.0),
                        ),
                );
                if is_open {
                    details.child(self.sections(blocks, id))
                } else {
                    details
                }
            }
            Block::Footnote { name, blocks } => {
                let key = format!("fn-{}", slug(name));
                self.callout(p.border)
                    .key(format!("heading-{key}"))
                    .child(
                        text(format!("[{name}]"))
                            .font(TextStyle::new(13.0, 600.0))
                            .color(p.text_secondary),
                    )
                    .child(self.sections(blocks, id))
            }
        };
        Some(content)
    }

    fn callout(&self, color: Color) -> El {
        col()
            .w_full()
            .gap(8.0)
            .px(14.0)
            .py(6.0)
            .border_sides([0.0, 0.0, 0.0, 3.0], color)
    }

    fn inlines(&self, inlines: &[Inline], font: TextStyle, color: Color) -> El {
        let mut rich = InlineText::default();
        self.collect(inlines, Span::default(), &mut rich);
        let mut content = text(rich.text)
            .font(font)
            .color(color)
            .wrap()
            .selectable(true)
            .spans(rich.spans)
            .strikes(rich.strikes)
            .on_link(State::follow_link);
        for link in rich.links {
            content = content.link(link);
        }
        for (range, image) in rich.images {
            content = content.inline_image(range, image);
        }
        content
    }

    fn collect(&self, inlines: &[Inline], style: Span, out: &mut InlineText) {
        let p = self.palette;
        for inline in inlines {
            let start = out.text.len();
            match inline {
                Inline::Text(value) => out.push(value, style.clone()),
                Inline::Code(value) => out.push(value, style.clone().mono().bg(p.code_bg, 2.0)),
                Inline::SoftBreak => out.text.push(' '),
                Inline::HardBreak => out.text.push('\n'),
                Inline::Strong(children) => self.collect(children, style.clone().bold(), out),
                Inline::Emphasis(children) => self.collect(children, style.clone().italic(), out),
                Inline::Strike(children) => {
                    self.collect(children, style.clone(), out);
                    out.strikes.push((start, out.text.len(), None));
                }
                Inline::Link { dest, children } => {
                    self.collect(
                        children,
                        style.clone().color(p.accent).underline(p.accent),
                        out,
                    );
                    out.links
                        .push(Link::new(start..out.text.len(), dest).href(dest));
                }
                Inline::Image { alt, dest, width } => {
                    out.push(if alt.is_empty() { "Image" } else { alt }, style.clone());
                    if let Some((image, [w, h])) = self.loaded_image(dest, *width) {
                        out.images.push((
                            start..out.text.len(),
                            InlineImage::new(image.pixels().clone(), w, h, 0.0),
                        ));
                    }
                }
            }
        }
    }

    fn media(&self, dest: &str, width: Option<ImageWidth>) -> Option<(Media, [f32; 2])> {
        let media = self.state.media.as_ref()?.get(dest, self.base_dir)?;
        let [intrinsic_w, intrinsic_h] = match &media {
            Media::Image(image) => image.intrinsic_size()?,
            // Until the first frame arrives, hold a 16:9 box at the requested width.
            Media::Video(player) => player
                .natural_size()
                .map_or([self.width, self.width * 9.0 / 16.0], |(w, h)| {
                    [w as f32, h as f32]
                }),
        };
        if intrinsic_w <= 0.0 || intrinsic_h <= 0.0 {
            return None;
        }
        let target_w = match width {
            Some(ImageWidth::Px(w)) => w,
            Some(ImageWidth::Percent(percent)) => self.width * percent / 100.0,
            None => intrinsic_w,
        };
        let w = target_w.clamp(1.0, self.width);
        Some((media, [w, (w * intrinsic_h / intrinsic_w).max(1.0)]))
    }

    fn loaded_image(&self, dest: &str, width: Option<ImageWidth>) -> Option<(Image, [f32; 2])> {
        match self.media(dest, width)? {
            (Media::Image(image), size) => Some((image, size)),
            (Media::Video(_), _) => None,
        }
    }

    fn image(&self, image: &ImageRef) -> El {
        let label = if image.alt.is_empty() {
            "Image"
        } else {
            &image.alt
        };
        let mut element = match self.media(&image.dest, image.width) {
            Some((Media::Image(loaded), [w, h])) => el()
                .size(w, h)
                .pixels(loaded.pixels())
                .role("img")
                .label(label),
            Some((Media::Video(player), [w, h])) => return self.video(player, label, w, h),
            None => text(label)
                .font(TextStyle::new(13.0, 400.0))
                .color(self.palette.text_muted)
                .wrap(),
        };
        if let Some(destination) = image.link.clone() {
            element = element
                .role("link")
                .label(label)
                .focusable(true)
                .on_press_tx(move |s: &mut State, tx| s.follow_link(&destination, tx));
        }
        element
    }

    /// A looping video that plays and pauses on click, with sound while playing.
    fn video(&self, player: Player, label: &str, w: f32, h: f32) -> El {
        let playing = player.is_playing();
        let failed = matches!(player.state(), PlayerState::Failed(_));
        let mut element = el()
            .size(w, h)
            .radius(6.0)
            .fill(Color::BLACK)
            .video(&player, SurfaceFit::Fit)
            .role("button")
            .label(if playing {
                format!("Pause {label}")
            } else {
                format!("Play {label}")
            })
            .focusable(true)
            .on_press_tx(move |_: &mut State, _| {
                if player.is_playing() {
                    player.pause();
                } else {
                    player.set_muted(false);
                    player.play();
                }
            });
        if failed {
            element = element.center().child(
                text(format!("Can’t play {label}"))
                    .font(TextStyle::new(13.0, 400.0))
                    .color(Color::WHITE.alpha(0.8)),
            );
        } else if !playing {
            let badge = 56.0_f32.min(w).min(h);
            element = element.child(
                el().absolute((w - badge) / 2.0, (h - badge) / 2.0)
                    .size(badge, badge)
                    .radius(badge / 2.0)
                    .fill(Color::BLACK.alpha(0.55))
                    .center()
                    .child(
                        text("▶")
                            .font(TextStyle::new(badge * 0.4, 400.0))
                            .color(Color::WHITE),
                    ),
            );
        }
        element
    }
}

#[derive(Default)]
struct InlineText {
    text: String,
    spans: Vec<Span>,
    strikes: Vec<(usize, usize, Option<Color>)>,
    links: Vec<Link>,
    images: Vec<(Range<usize>, InlineImage)>,
}

impl InlineText {
    fn push(&mut self, text: &str, mut style: Span) {
        style.start = self.text.len() as u32;
        self.text.push_str(text);
        style.end = self.text.len() as u32;
        self.spans.push(style);
    }
}
