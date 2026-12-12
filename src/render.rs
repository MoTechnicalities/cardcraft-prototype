use std::path::Path;

use fontdue::{
    Font, FontSettings,
    layout::{CoordinateSystem, HorizontalAlign, Layout, LayoutSettings, TextStyle, VerticalAlign},
};
use thiserror::Error;
use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

use crate::model::{CardObject, CardScene, ImageFit, StackProject};

const BUTTON_FILL: Rgb = Rgb::new(8, 145, 178);
const BUTTON_TEXT: Rgb = Rgb::new(255, 255, 255);
const DEFAULT_FILL: Rgb = Rgb::new(224, 242, 254);
const DEFAULT_STROKE: Rgb = Rgb::new(2, 132, 199);
const DEFAULT_TEXT: Rgb = Rgb::new(31, 41, 55);

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("card '{0}' does not exist")]
    MissingCard(String),
    #[error("canvas dimensions must round to at least one pixel")]
    InvalidCanvas,
    #[error("could not load the bundled renderer font: {0}")]
    Font(String),
    #[error("could not create the output image")]
    Image,
    #[error("could not render image asset {path}: {message}")]
    Asset { path: String, message: String },
    #[error("could not encode {path}: {message}")]
    Write { path: String, message: String },
}

pub fn render_card_to_png(
    project: &StackProject,
    card_id: &str,
    output: impl AsRef<Path>,
) -> Result<(), RenderError> {
    let scene = project
        .scene(card_id)
        .ok_or_else(|| RenderError::MissingCard(card_id.to_owned()))?;
    let pixmap = render_scene(&scene)?;
    let output = output.as_ref();
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| RenderError::Write {
            path: parent.display().to_string(),
            message: error.to_string(),
        })?;
    }
    pixmap.save_png(output).map_err(|error| RenderError::Write {
        path: output.display().to_string(),
        message: error.to_string(),
    })
}

fn render_scene(scene: &CardScene) -> Result<Pixmap, RenderError> {
    let width = rounded_dimension(scene.canvas.width)?;
    let height = rounded_dimension(scene.canvas.height)?;
    let mut pixmap = Pixmap::new(width, height).ok_or(RenderError::Image)?;
    pixmap.fill(Color::WHITE);
    let fonts = [
        load_font(epaint_default_fonts::UBUNTU_LIGHT, "Ubuntu Light")?,
        load_font(epaint_default_fonts::HACK_REGULAR, "Hack")?,
    ];

    for scene_object in &scene.objects {
        render_object(&mut pixmap, &fonts, &scene.root, &scene_object.object)?;
    }
    Ok(pixmap)
}

fn load_font(bytes: &[u8], name: &str) -> Result<Font, RenderError> {
    Font::from_bytes(bytes, FontSettings::default())
        .map_err(|error| RenderError::Font(format!("{name}: {error}")))
}

fn render_object(
    pixmap: &mut Pixmap,
    fonts: &[Font],
    root: &Path,
    object: &CardObject,
) -> Result<(), RenderError> {
    match object {
        CardObject::Text {
            x,
            y,
            width,
            height,
            text,
            size,
            color,
            ..
        } => {
            draw_text(
                pixmap,
                fonts,
                TextBox::new(*x, *y, *width, *height),
                text,
                *size,
                parse_color(color, DEFAULT_TEXT),
                TextAlignment::TopLeft,
            );
            Ok(())
        }
        CardObject::Rectangle {
            x,
            y,
            width,
            height,
            fill,
            stroke,
            ..
        } => {
            draw_rectangle(
                pixmap,
                *x,
                *y,
                *width,
                *height,
                parse_color(fill, DEFAULT_FILL),
                parse_color(stroke, DEFAULT_STROKE),
            );
            Ok(())
        }
        CardObject::Button {
            x,
            y,
            width,
            height,
            label,
            fill,
            stroke,
            text_color,
            ..
        } => {
            draw_rectangle(
                pixmap,
                *x,
                *y,
                *width,
                *height,
                parse_color(fill, BUTTON_FILL),
                parse_color(stroke, BUTTON_FILL),
            );
            draw_text(
                pixmap,
                fonts,
                TextBox::new(*x, *y, *width, *height),
                label,
                18.0,
                parse_color(text_color, BUTTON_TEXT),
                TextAlignment::Center,
            );
            Ok(())
        }
        CardObject::Image {
            x,
            y,
            width,
            height,
            asset,
            fit,
            ..
        } => draw_image(pixmap, root, *x, *y, *width, *height, asset, *fit),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_image(
    pixmap: &mut Pixmap,
    root: &Path,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    asset: &str,
    fit: ImageFit,
) -> Result<(), RenderError> {
    let path = root.join(asset);
    let decoded = image::open(&path).map_err(|error| RenderError::Asset {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    let target_width = rounded_dimension(width)?;
    let target_height = rounded_dimension(height)?;
    let (rendered, offset_x, offset_y) = match fit {
        ImageFit::Stretch => (
            decoded.resize_exact(
                target_width,
                target_height,
                image::imageops::FilterType::Lanczos3,
            ),
            0,
            0,
        ),
        ImageFit::Cover => (
            decoded.resize_to_fill(
                target_width,
                target_height,
                image::imageops::FilterType::Lanczos3,
            ),
            0,
            0,
        ),
        ImageFit::Contain => {
            let rendered = decoded.resize(
                target_width,
                target_height,
                image::imageops::FilterType::Lanczos3,
            );
            let offset_x = (target_width - rendered.width()) / 2;
            let offset_y = (target_height - rendered.height()) / 2;
            (rendered, offset_x, offset_y)
        }
    };
    blend_rgba_image(
        pixmap,
        &rendered.to_rgba8(),
        x.round() as i32 + offset_x as i32,
        y.round() as i32 + offset_y as i32,
    );
    Ok(())
}

fn blend_rgba_image(
    pixmap: &mut Pixmap,
    image: &image::RgbaImage,
    destination_x: i32,
    destination_y: i32,
) {
    let canvas_width = pixmap.width() as i32;
    let canvas_height = pixmap.height() as i32;
    let stride = pixmap.width() as usize * 4;
    let data = pixmap.data_mut();
    for (source_x, source_y, pixel) in image.enumerate_pixels() {
        let x = destination_x + source_x as i32;
        let y = destination_y + source_y as i32;
        if x < 0 || y < 0 || x >= canvas_width || y >= canvas_height {
            continue;
        }
        let alpha = u32::from(pixel[3]);
        let offset = y as usize * stride + x as usize * 4;
        blend_channel(&mut data[offset], pixel[0], alpha);
        blend_channel(&mut data[offset + 1], pixel[1], alpha);
        blend_channel(&mut data[offset + 2], pixel[2], alpha);
        data[offset + 3] = 255;
    }
}

fn draw_rectangle(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    fill: Rgb,
    stroke: Rgb,
) {
    let Some(rect) = Rect::from_xywh(x, y, width, height) else {
        return;
    };
    let mut fill_paint = Paint::default();
    fill_paint.set_color_rgba8(fill.red, fill.green, fill.blue, 255);
    pixmap.fill_rect(rect, &fill_paint, Transform::identity(), None);

    let path = PathBuilder::from_rect(rect);
    let mut stroke_paint = Paint::default();
    stroke_paint.set_color_rgba8(stroke.red, stroke.green, stroke.blue, 255);
    let stroke_style = Stroke {
        width: 2.0,
        ..Stroke::default()
    };
    pixmap.stroke_path(
        &path,
        &stroke_paint,
        &stroke_style,
        Transform::identity(),
        None,
    );
}

fn draw_text(
    pixmap: &mut Pixmap,
    fonts: &[Font],
    bounds: TextBox,
    text: &str,
    size: f32,
    color: Rgb,
    alignment: TextAlignment,
) {
    let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
    let (horizontal_align, vertical_align) = match alignment {
        TextAlignment::TopLeft => (HorizontalAlign::Left, VerticalAlign::Top),
        TextAlignment::Center => (HorizontalAlign::Center, VerticalAlign::Middle),
    };
    layout.reset(&LayoutSettings {
        x: bounds.x,
        y: bounds.y,
        max_width: Some(bounds.width),
        max_height: Some(bounds.height),
        horizontal_align,
        vertical_align,
        line_height: 1.15,
        ..LayoutSettings::default()
    });
    append_with_fallback(&mut layout, fonts, text, size);

    for glyph in layout.glyphs() {
        let (_, bitmap) = fonts[glyph.font_index].rasterize_config(glyph.key);
        blend_glyph(pixmap, glyph, &bitmap, bounds, color);
    }
}

fn append_with_fallback(layout: &mut Layout, fonts: &[Font], text: &str, size: f32) {
    let mut run_start = 0;
    let mut run_font = None;
    for (offset, character) in text.char_indices() {
        let font_index = fallback_font_index(fonts, character);
        if let Some(previous_font) = run_font
            && previous_font != font_index
        {
            layout.append(
                fonts,
                &TextStyle::new(&text[run_start..offset], size, previous_font),
            );
            run_start = offset;
        }
        run_font = Some(font_index);
    }
    if let Some(font_index) = run_font {
        layout.append(fonts, &TextStyle::new(&text[run_start..], size, font_index));
    }
}

fn fallback_font_index(fonts: &[Font], character: char) -> usize {
    fonts
        .iter()
        .position(|font| font.has_glyph(character))
        .unwrap_or(0)
}

fn blend_glyph(
    pixmap: &mut Pixmap,
    glyph: &fontdue::layout::GlyphPosition,
    bitmap: &[u8],
    bounds: TextBox,
    color: Rgb,
) {
    let canvas_width = pixmap.width() as i32;
    let canvas_height = pixmap.height() as i32;
    let clip_left = bounds.x.floor() as i32;
    let clip_top = bounds.y.floor() as i32;
    let clip_right = (bounds.x + bounds.width).ceil() as i32;
    let clip_bottom = (bounds.y + bounds.height).ceil() as i32;
    let glyph_x = glyph.x.floor() as i32;
    let glyph_y = glyph.y.floor() as i32;
    let stride = pixmap.width() as usize * 4;
    let data = pixmap.data_mut();

    for local_y in 0..glyph.height {
        let y = glyph_y + local_y as i32;
        if y < 0 || y >= canvas_height || y < clip_top || y >= clip_bottom {
            continue;
        }
        for local_x in 0..glyph.width {
            let x = glyph_x + local_x as i32;
            if x < 0 || x >= canvas_width || x < clip_left || x >= clip_right {
                continue;
            }
            let alpha = u32::from(bitmap[local_y * glyph.width + local_x]);
            if alpha == 0 {
                continue;
            }
            let offset = y as usize * stride + x as usize * 4;
            blend_channel(&mut data[offset], color.red, alpha);
            blend_channel(&mut data[offset + 1], color.green, alpha);
            blend_channel(&mut data[offset + 2], color.blue, alpha);
            data[offset + 3] = 255;
        }
    }
}

fn blend_channel(destination: &mut u8, source: u8, alpha: u32) {
    let inverse = 255 - alpha;
    *destination =
        ((u32::from(source) * alpha + u32::from(*destination) * inverse + 127) / 255) as u8;
}

fn rounded_dimension(value: f32) -> Result<u32, RenderError> {
    let rounded = value.round();
    if rounded < 1.0 || rounded > u32::MAX as f32 {
        return Err(RenderError::InvalidCanvas);
    }
    Ok(rounded as u32)
}

#[derive(Clone, Copy)]
enum TextAlignment {
    TopLeft,
    Center,
}

#[derive(Clone, Copy)]
struct TextBox {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl TextBox {
    const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Clone, Copy)]
struct Rgb {
    red: u8,
    green: u8,
    blue: u8,
}

impl Rgb {
    const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

fn parse_color(value: &str, fallback: Rgb) -> Rgb {
    let value = value.strip_prefix('#').unwrap_or(value);
    if value.len() != 6 {
        return fallback;
    }
    let Ok(red) = u8::from_str_radix(&value[0..2], 16) else {
        return fallback;
    };
    let Ok(green) = u8::from_str_radix(&value[2..4], 16) else {
        return fallback;
    };
    let Ok(blue) = u8::from_str_radix(&value[4..6], 16) else {
        return fallback;
    };
    Rgb::new(red, green, blue)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tempfile::tempdir;
    use tiny_skia::Pixmap;

    use crate::load_stack;

    use super::{RenderError, render_card_to_png};

    #[test]
    fn demo_card_renders_to_png() {
        let project = load_stack(demo_stack()).expect("demo stack should load");
        let directory = tempdir().expect("temporary directory should exist");
        let output = directory.path().join("home.png");

        render_card_to_png(&project, "home", &output).expect("home card should render");
        let image = Pixmap::load_png(output).expect("render should be a valid PNG");

        assert_eq!((image.width(), image.height()), (960, 600));
        assert!(
            image
                .pixels()
                .iter()
                .any(|pixel| pixel.red() != 255 || pixel.green() != 255 || pixel.blue() != 255)
        );
        let controller_fill = image.pixels()[280 * image.width() as usize + 120];
        assert_eq!(
            (
                controller_fill.red(),
                controller_fill.green(),
                controller_fill.blue()
            ),
            (219, 234, 254)
        );
    }

    #[test]
    fn missing_card_is_reported() {
        let project = load_stack(demo_stack()).expect("demo stack should load");
        let directory = tempdir().expect("temporary directory should exist");

        let error = render_card_to_png(&project, "missing", directory.path().join("missing.png"))
            .expect_err("missing card should fail");

        assert!(matches!(error, RenderError::MissingCard(id) if id == "missing"));
    }

    #[test]
    fn featured_stack_renders_image_assets() {
        let project = load_stack(featured_stack()).expect("featured stack should load");
        let directory = tempdir().expect("temporary directory should exist");
        let output = directory.path().join("overview.png");

        render_card_to_png(&project, "overview", &output).expect("overview should render");
        let image = Pixmap::load_png(output).expect("render should be a valid PNG");
        let image_pixel = image.pixels()[300 * image.width() as usize + 900];

        assert_eq!((image.width(), image.height()), (1200, 760));
        assert_ne!(
            (image_pixel.red(), image_pixel.green(), image_pixel.blue()),
            (247, 244, 237)
        );
    }

    fn demo_stack() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/demo-stack")
    }

    fn featured_stack() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/home-systems-stack")
    }
}
