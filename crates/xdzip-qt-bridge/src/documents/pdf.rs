//! Static page content only. Called in the bounded, disposable document process.
use hayro::hayro_interpret::{
    self as pdf, BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterSettings, RenderContent, SoftMask, TransformExt,
    font::GlyphRun,
    hayro_cmap::BfString,
    kurbo::{BezPath, Rect},
};
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use serde_json::json;

#[derive(Default)]
struct Text {
    content: String,
    baseline: Option<f64>,
}
impl<'a> Device<'a> for Text {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            if self.content.len() >= 256 * 1024 {
                break;
            }
            let y = (props.transform * glyph.transform()).as_coeffs()[5];
            if self.baseline.is_some_and(|old| (old - y).abs() > 2.0) {
                self.content.push('\n');
            }
            self.baseline = Some(y);
            match glyph.as_unicode() {
                Some(BfString::Char(c)) => self.content.push(c),
                Some(BfString::String(s)) => self.content.push_str(&s),
                None => {}
            }
        }
    }
}

pub(super) fn preview(bytes: &[u8], index: i32) -> Result<Vec<u8>, &'static str> {
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("limit");
    }
    if !bytes.starts_with(b"%PDF-") {
        return Err("invalid");
    }
    let doc = Pdf::new(bytes.to_vec()).map_err(|e| match e {
        LoadPdfError::Decryption(_) => "encrypted",
        _ => "invalid",
    })?;
    let pages = doc.pages();
    if pages.is_empty() || pages.len() > 500 {
        return Err("limit");
    }
    // Do not interpret annotations, forms, destinations or document actions.
    // The default resource callbacks use embedded fonts and CMaps only.
    let settings = InterpreterSettings {
        render_content: RenderContent::PAGE,
        ..Default::default()
    };
    if index >= 0 {
        let page = pages.get(index as usize).ok_or("invalid")?;
        let (w, h) = page.render_dimensions();
        let scale = (2400.0 / w.max(h)).min(3.0);
        if !(w * scale >= 1.0 && h * scale >= 1.0 && w * scale <= 2401.0 && h * scale <= 2401.0) {
            return Err("limit");
        }
        let image = hayro::render(
            page,
            &hayro::RenderCache::new(),
            &settings,
            &Default::default(),
            &hayro::PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: hayro::vello_cpu::color::palette::css::WHITE,
            },
        );
        let mut out = b"RGBA".to_vec();
        out.extend(image.width().to_le_bytes());
        out.extend(image.height().to_le_bytes());
        out.extend_from_slice(image.data_as_u8_slice());
        return Ok(out);
    }
    let mut result = Vec::new();
    let cache = pdf::InterpreterCache::new();
    let mut size = 0;
    for page in pages.iter() {
        let (w, h) = page.render_dimensions();
        if !(1.0..=20000.0).contains(&w)
            || !(1.0..=20000.0).contains(&h)
            || !(0.05..=20.0).contains(&(w / h))
        {
            return Err("limit");
        }
        if index == -2 {
            result.push(json!({"width":w,"height":h}));
            continue;
        }
        let mut ctx = pdf::Context::new(
            page.initial_transform(true).to_kurbo(),
            Rect::new(0., 0., f64::from(w), f64::from(h)),
            &cache,
            page.xref(),
            settings.clone(),
        );
        let mut text = Text::default();
        pdf::interpret_page(page, &mut ctx, &mut text);
        size += text.content.len();
        if size > 4 * 1024 * 1024 || text.content.len() >= 256 * 1024 {
            return Err("limit");
        }
        result.push(json!({"width":w,"height":h,"text":text.content}));
    }
    serde_json::to_vec(&json!({"pages":result})).map_err(|_| "invalid")
}
