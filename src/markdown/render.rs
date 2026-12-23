//! Math, Mermaid diagrams and images, rendered in the background into textures for the reader.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, Sender};
use egui::{ColorImage, TextureHandle, TextureOptions, Vec2, vec2};
use resvg::{tiny_skia, usvg};

use crate::theme;

/// The largest texture side; bigger pictures are scaled down.
const MAX_PIXELS: f32 = 4096.0;
/// Math is set a little larger than the text around it, as KaTeX does.
pub const MATH_EM: f32 = theme::PROSE * 1.21;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Visual {
    Math { tex: String, display: bool },
    Mermaid(String),
    Image(PathBuf),
}

pub enum State {
    Pending,
    Ready {
        texture: TextureHandle,
        /// The size in points.
        size: Vec2,
        /// Distance from the top to the baseline, in points, for inline math.
        baseline: f32,
    },
    Failed(String),
}

struct Picture {
    image: ColorImage,
    size: Vec2,
    baseline: f32,
}

type Key = (Visual, u32);

pub struct Visuals {
    entries: HashMap<Key, State>,
    used: HashSet<Key>,
    jobs: Option<Sender<(Visual, f32)>>,
    done: Receiver<(Visual, u32, Result<Picture, String>)>,
    worker: Option<JoinHandle<()>>,
}

fn scale_key(pixels_per_point: f32) -> u32 {
    (pixels_per_point * 4.0).round() as u32
}

impl Visuals {
    pub fn new(repaint: Option<egui::Context>) -> Self {
        let (jobs, job_receiver) = crossbeam_channel::unbounded::<(Visual, f32)>();
        let (sender, done) = crossbeam_channel::unbounded();
        let worker = std::thread::Builder::new()
            .name("lineleaf-render".into())
            .spawn(move || {
                let mut diagrams: Option<Result<merman::Renderer, String>> = None;
                while let Ok((visual, scale)) = job_receiver.recv() {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        render(&visual, scale, &mut diagrams)
                    }))
                    .unwrap_or_else(|_| Err("The renderer failed.".into()));
                    if sender.send((visual, scale_key(scale), result)).is_err() {
                        break;
                    }
                    if let Some(context) = &repaint {
                        context.request_repaint();
                    }
                }
            })
            .expect("the render thread starts");
        Self {
            entries: HashMap::new(),
            used: HashSet::new(),
            jobs: Some(jobs),
            done,
            worker: Some(worker),
        }
    }

    /// Takes finished pictures and forgets those that were not shown in the last frame.
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        for (visual, scale, result) in self.done.try_iter() {
            let key = (visual, scale);
            if !self.entries.contains_key(&key) {
                continue;
            }
            let state = match result {
                Ok(picture) => State::Ready {
                    texture: ctx.load_texture(
                        "lineleaf-visual",
                        picture.image,
                        TextureOptions::LINEAR,
                    ),
                    size: picture.size,
                    baseline: picture.baseline,
                },
                Err(error) => State::Failed(error),
            };
            self.entries.insert(key, state);
        }
        let used = std::mem::take(&mut self.used);
        if !used.is_empty() {
            self.entries
                .retain(|key, state| used.contains(key) || matches!(state, State::Pending));
        }
    }

    /// The state of a visual at the current scale, requested when it is new.
    pub fn get(&mut self, ctx: &egui::Context, visual: &Visual) -> &State {
        let scale = ctx.pixels_per_point();
        let key = (visual.clone(), scale_key(scale));
        self.used.insert(key.clone());
        self.entries.entry(key).or_insert_with(|| {
            if let Some(jobs) = &self.jobs {
                let _ = jobs.send((visual.clone(), scale));
            }
            State::Pending
        })
    }

    pub fn is_busy(&self) -> bool {
        self.entries
            .values()
            .any(|state| matches!(state, State::Pending))
    }
}

impl Drop for Visuals {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn render(
    visual: &Visual,
    scale: f32,
    diagrams: &mut Option<Result<merman::Renderer, String>>,
) -> Result<Picture, String> {
    match visual {
        Visual::Math { tex, display } => render_math(tex, *display, scale),
        Visual::Mermaid(source) => {
            let renderer = diagrams
                .get_or_insert_with(diagram_renderer)
                .as_ref()
                .map_err(Clone::clone)?;
            let svg = renderer
                .render_outlined_svg(source)
                .map_err(|error| error.to_string())?;
            // Mermaid's light drop shadows do not belong on the dark page.
            static SHADOW: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
                regex::Regex::new(r#" filter="url\(#[^)"]*\)""#).expect("a valid pattern")
            });
            rasterize(&SHADOW.replace_all(svg.svg(), ""), scale, 0.0)
        }
        Visual::Image(path) => render_image(path, scale),
    }
}

fn render_math(tex: &str, display: bool, scale: f32) -> Result<Picture, String> {
    let ast = ratex_parser::parse(tex).map_err(|error| error.to_string())?;
    let [r, g, b, _] = theme::TEXT.to_array();
    let options = ratex_layout::LayoutOptions {
        style: if display {
            ratex_types::MathStyle::Display
        } else {
            ratex_types::MathStyle::Text
        },
        color: ratex_types::color::Color {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a: 1.0,
        },
        ..Default::default()
    };
    let layout = ratex_layout::layout(&ast, &options);
    ratex_layout::validate_layout(&layout).map_err(|error| error.to_string())?;
    let list = ratex_layout::to_display_list(&layout);
    let padding = 1.0;
    let svg = ratex_svg::render_to_svg(
        &list,
        &ratex_svg::SvgOptions {
            font_size: f64::from(MATH_EM),
            padding,
            embed_glyphs: true,
            ..Default::default()
        },
    );
    let baseline = (list.height * f64::from(MATH_EM) + padding) as f32;
    rasterize(&svg, scale, baseline)
}

fn diagram_renderer() -> Result<merman::Renderer, String> {
    use merman::svg::export::NativeFontContext;
    use merman::{
        LayoutBackend, MermaidEngine, OperationControl, Renderer, SourcePresentationConfig,
    };
    let hex =
        |color: egui::Color32| format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
    let fonts = NativeFontContext::from_font_bytes(
        [
            include_bytes!("../../assets/fonts/Inter.ttf").to_vec(),
            include_bytes!("../../assets/fonts/Inter-SemiBold.ttf").to_vec(),
        ],
        Default::default(),
        &OperationControl::new(),
    )
    .map_err(|error| error.to_string())?;
    let site = SourcePresentationConfig::from_value(serde_json::json!({
        "theme": "base",
        "darkMode": true,
        "fontFamily": "Inter",
        "themeVariables": {
            "background": hex(theme::RAISED),
            "mainBkg": hex(theme::CONTROL),
            "primaryColor": hex(theme::CONTROL),
            "primaryBorderColor": hex(theme::BORDER_STRONG),
            "primaryTextColor": hex(theme::TEXT),
            "secondaryColor": hex(theme::HOVERED),
            "secondaryBorderColor": hex(theme::BORDER_STRONG),
            "secondaryTextColor": hex(theme::TEXT),
            "tertiaryColor": hex(theme::RAISED),
            "tertiaryBorderColor": hex(theme::BORDER),
            "tertiaryTextColor": hex(theme::TEXT),
            "nodeBorder": hex(theme::BORDER_STRONG),
            "clusterBkg": hex(theme::WELL),
            "clusterBorder": hex(theme::BORDER),
            "lineColor": hex(theme::MUTED),
            "textColor": hex(theme::TEXT),
            "titleColor": hex(theme::TEXT),
            "edgeLabelBackground": hex(theme::RAISED),
            "noteBkgColor": hex(theme::WARNING_BG),
            "noteBorderColor": hex(theme::WARNING_BORDER),
            "noteTextColor": hex(theme::TEXT),
            "actorBkg": hex(theme::CONTROL),
            "actorBorder": hex(theme::BORDER_STRONG),
            "actorTextColor": hex(theme::TEXT),
            "signalColor": hex(theme::TEXT_SECONDARY),
            "signalTextColor": hex(theme::TEXT),
            "labelBoxBkgColor": hex(theme::CONTROL),
            "labelTextColor": hex(theme::TEXT),
            "fontSize": "14px"
        }
    }));
    Ok(Renderer::builder()
        .with_default_layout(LayoutBackend::Dagre)
        .with_native_font_context(fonts)
        .map_err(|error| error.to_string())?
        .build()
        .map_err(|error| error.to_string())?
        .with_presentation_engine(MermaidEngine::new().with_site_config(site)))
}

/// The app's own fonts, for the text in SVG images.
static FONTS: LazyLock<usvg::FontdbResolver> = LazyLock::new(|| {
    usvg::FontdbResolver::new(|| {
        let mut fonts = usvg::fontdb::Database::new();
        for font in [
            &include_bytes!("../../assets/fonts/Inter.ttf")[..],
            &include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")[..],
            &include_bytes!("../../assets/fonts/JetBrainsMono.ttf")[..],
        ] {
            fonts.load_font_data(font.to_vec());
        }
        // The serif family also stands in for every font that is not there.
        fonts.set_serif_family("Inter");
        fonts.set_sans_serif_family("Inter");
        fonts.set_cursive_family("Inter");
        fonts.set_fantasy_family("Inter");
        fonts.set_monospace_family("JetBrains Mono");
        fonts
    })
});

/// Renders an SVG at its own size in points, with `scale` pixels per point.
fn rasterize(svg: &str, scale: f32, baseline: f32) -> Result<Picture, String> {
    let resolvers = usvg::Resolvers {
        font: &*FONTS,
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &resolvers)
        .map_err(|error| error.to_string())?;
    let size = vec2(tree.size().width(), tree.size().height());
    let scale = scale.min(MAX_PIXELS / size.x.max(size.y).max(1.0));
    let width = (size.x * scale).ceil().max(1.0) as u32;
    let height = (size.y * scale).ceil().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("The picture is empty.")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok(Picture {
        image: ColorImage::from_rgba_premultiplied(
            [width as usize, height as usize],
            pixmap.data(),
        ),
        size,
        baseline,
    })
}

fn render_image(path: &PathBuf, scale: f32) -> Result<Picture, String> {
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let is_svg = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
    if is_svg {
        let text = String::from_utf8(bytes).map_err(|_| "The picture is not valid SVG.")?;
        return rasterize(&text, scale, 0.0);
    }
    let image = image::load_from_memory(&bytes).map_err(|error| error.to_string())?;
    let size = vec2(image.width() as f32, image.height() as f32);
    let image = if size.x.max(size.y) > MAX_PIXELS {
        image.thumbnail(MAX_PIXELS as u32, MAX_PIXELS as u32)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    Ok(Picture {
        image: ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        ),
        size,
        baseline: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_images_show_their_text() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="20">
            <text y="15" font-family="Arial">Label</text></svg>"#;
        let picture = rasterize(svg, 1.0, 0.0).unwrap();
        assert!(picture.image.pixels().iter().any(|pixel| pixel.a() > 0));
    }

    #[test]
    fn math_and_diagrams_render() {
        let mut diagrams = None;
        let math = render(
            &Visual::Math {
                tex: r"\frac{a}{b}".into(),
                display: true,
            },
            2.0,
            &mut diagrams,
        )
        .unwrap();
        assert!(math.size.y > MATH_EM && math.baseline > 0.0);
        assert!(
            render(
                &Visual::Math {
                    tex: r"\frac{a}{".into(),
                    display: false
                },
                1.0,
                &mut diagrams
            )
            .is_err()
        );
        let diagram = render(
            &Visual::Mermaid("flowchart LR\n  A --> B".into()),
            1.0,
            &mut diagrams,
        )
        .unwrap();
        assert!(diagram.size.x > 50.0);
        let error = render(
            &Visual::Mermaid("flowchart LR\n  A -->".into()),
            1.0,
            &mut diagrams,
        );
        assert!(error.is_err());
        // Every kind the web terminal draws renders, and the ones it does not draw render too.
        for source in [
            "stateDiagram-v2\n  [*] --> Open",
            "sequenceDiagram\n  A->>B: Hi",
            "classDiagram\n  class Table",
            "erDiagram\n  ROW ||--o{ CELL : has",
            "xychart-beta\n  bar [1, 2, 3]",
            "pie\n  \"a\" : 1\n  \"b\" : 2",
            "mindmap\n  root\n    leaf",
        ] {
            let result = render(&Visual::Mermaid(source.into()), 1.0, &mut diagrams);
            assert!(result.is_ok(), "{source}: {:?}", result.err());
        }
    }
}
