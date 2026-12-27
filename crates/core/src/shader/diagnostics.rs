//! Diagnostic text is the only part of the canvas that requires fonts.
use eframe::egui::{self, Color32, FontFamily, Rect, vec2};

#[derive(Default)]
pub(super) struct Overlay {
    #[cfg(any(not(target_arch = "wasm32"), feature = "diagnostic-font"))]
    attempted: bool,
    #[cfg(all(target_arch = "wasm32", not(feature = "diagnostic-font")))]
    atlas: Option<browser::Atlas>,
}

impl Overlay {
    pub(super) fn paint(&mut self, ui: &egui::Ui, rect: Rect, text: String) {
        let painter = ui.painter().with_clip_rect(rect);
        let origin = rect.min + vec2(12.0, 12.0);
        let width = (rect.width() - 24.0).max(1.0);
        let has_mono = ui.ctx().fonts(|fonts| {
            fonts
                .definitions()
                .families
                .get(&FontFamily::Monospace)
                .is_some_and(|family| !family.is_empty())
        });
        if !has_mono {
            #[cfg(any(not(target_arch = "wasm32"), feature = "diagnostic-font"))]
            if !self.attempted {
                self.attempted = true;
                install_font(ui.ctx());
            }
            #[cfg(all(target_arch = "wasm32", not(feature = "diagnostic-font")))]
            {
                if self.atlas.is_none() {
                    self.atlas = browser::Atlas::new(ui.ctx());
                }
                if let Some(atlas) = &self.atlas {
                    atlas.paint(&painter, origin, width, &text);
                }
            }
            return;
        }
        let galley = painter.layout(text, egui::FontId::monospace(12.0), Color32::WHITE, width);
        background(&painter, Rect::from_min_size(origin, galley.size()));
        painter.galley(origin, galley, Color32::WHITE);
    }
}

fn background(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect.expand(4.0), 4.0, Color32::from_black_alpha(180));
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_use_one_font_and_reuse_the_host_family() {
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let mut overlay = Overlay::default();
        let draw = |overlay: &mut Overlay| {
            ctx.run_ui(Default::default(), |ui| {
                overlay.paint(ui, ui.max_rect(), "FPS: 30.0\ncamera: azimuth=0.000".into());
            })
        };
        let _ = draw(&mut overlay);
        let output = draw(&mut overlay);
        let count = ctx.fonts(|f| f.definitions().font_data.len());
        #[cfg(not(feature = "diagnostic-font"))]
        if count == 0 {
            // A headless system may have no installed fonts.
            assert!(system_font().is_none());
            return;
        }
        assert_eq!(count, 1);
        assert!(
            output
                .shapes
                .iter()
                .any(|s| matches!(s.shape, egui::Shape::Text(_)))
        );
        let mut embedded = Overlay::default();
        let _ = draw(&mut embedded);
        assert!(!embedded.attempted);
    }
}

#[cfg(any(not(target_arch = "wasm32"), feature = "diagnostic-font"))]
fn install_font(ctx: &egui::Context) {
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    #[cfg(feature = "diagnostic-font")]
    let data = egui::FontData::from_static(epaint_default_fonts::HACK_REGULAR);
    #[cfg(not(feature = "diagnostic-font"))]
    let Some(data) = system_font() else {
        return;
    };
    ctx.add_font(FontInsert::new(
        "COSMol diagnostics",
        data,
        vec![InsertFontFamily {
            family: FontFamily::Monospace,
            priority: FontPriority::Lowest,
        }],
    ));
    // New fonts become available on the next egui pass.
    ctx.request_discard("install diagnostic font");
}

#[cfg(all(not(target_arch = "wasm32"), not(feature = "diagnostic-font")))]
fn system_font() -> Option<egui::FontData> {
    use fontdb::{Database, Family, Query};
    let mut db = Database::new();
    db.load_system_fonts();
    let id = db
        .query(&Query {
            families: &[
                Family::Name("Consolas"),
                Family::Name("Menlo"),
                Family::Name("DejaVu Sans Mono"),
                Family::Name("Liberation Mono"),
                Family::Monospace,
            ],
            ..Default::default()
        })
        .or_else(|| db.faces().find(|face| face.monospaced).map(|face| face.id))?;
    db.with_face_data(id, |bytes, index| {
        let mut font = egui::FontData::from_owned(bytes.to_vec());
        font.index = index;
        font
    })
}

#[cfg(all(target_arch = "wasm32", not(feature = "diagnostic-font")))]
mod browser {
    use super::*;
    use eframe::wasm_bindgen::JsCast;
    use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

    // Rasterize printable ASCII once at 2x. The painter keeps diagnostics in
    // screenshots without a DOM overlay or a canvas readback on each frame.
    pub(super) struct Atlas(egui::TextureHandle);

    impl Atlas {
        pub(super) fn new(ctx: &egui::Context) -> Option<Self> {
            let canvas = web_sys::window()?
                .document()?
                .create_element("canvas")
                .ok()?
                .dyn_into::<HtmlCanvasElement>()
                .ok()?;
            canvas.set_width(256);
            canvas.set_height(192);
            let dc = canvas
                .get_context("2d")
                .ok()??
                .dyn_into::<CanvasRenderingContext2d>()
                .ok()?;
            dc.set_font("24px monospace");
            dc.set_fill_style_str("white");
            for i in 0..95 {
                dc.fill_text(
                    &char::from(32 + i).to_string(),
                    f64::from(i % 16) * 16.0,
                    f64::from(i / 16) * 32.0 + 24.0,
                )
                .ok()?;
            }
            let pixels = dc.get_image_data(0., 0., 256., 192.).ok()?.data();
            let image = egui::ColorImage::from_rgba_unmultiplied([256, 192], &pixels);
            Some(Self(ctx.load_texture(
                "COSMol diagnostics",
                image,
                egui::TextureOptions::LINEAR,
            )))
        }

        pub(super) fn paint(
            &self,
            painter: &egui::Painter,
            origin: egui::Pos2,
            width: f32,
            text: &str,
        ) {
            let cell = vec2(8., 16.);
            let mut mesh = egui::Mesh::with_texture(self.0.id());
            let mut pos = origin;
            for byte in text.bytes() {
                if byte == b'\n' || (pos.x > origin.x && pos.x + cell.x > origin.x + width) {
                    pos.x = origin.x;
                    pos.y += cell.y;
                }
                if (32..=126).contains(&byte) {
                    let i = byte - 32;
                    let uv = egui::pos2(f32::from(i % 16) / 16., f32::from(i / 16) / 6.);
                    mesh.add_rect_with_uv(
                        Rect::from_min_size(pos, cell),
                        Rect::from_min_size(uv, vec2(1. / 16., 1. / 6.)),
                        Color32::WHITE,
                    );
                    pos.x += cell.x;
                }
            }
            background(painter, mesh.calc_bounds());
            painter.add(mesh);
        }
    }
}
