use cosmol_viewer::{Antialiasing, ImageOptions, ImageRenderer};
use image::imageops::{FilterType, resize};
use std::{collections::HashSet, env, fs, path::Path};

// Only the site needs the titles and descriptions. The included examples
// also have standalone desktop entry points.
#[allow(dead_code)]
#[path = "../../../docs-web/src/page/collection/catalog.rs"]
mod catalog;
#[allow(dead_code)]
#[path = "../../../docs-web/src/page/collection/scenes.rs"]
mod scenes;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let public = env::args_os()
        .nth(1)
        .ok_or("expected the prepared public directory")?;
    let public = Path::new(&public);
    let output = public.join("gallery-thumbs");
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../cosmol_viewer/examples");
    let html = fs::read_to_string(public.join("gallery.html"))?;
    fs::create_dir_all(&output)?;
    // Keep the same logical line widths as the browser's 720 × 480 preview.
    let options = ImageOptions::new(720, 480).antialiasing(Antialiasing::supersampling(2)?);
    let mut previews = HashSet::new();
    for entry in catalog::ENTRIES {
        let id = entry.id;
        if !html.contains(&format!("/gallery-thumbs/{id}.webp")) {
            return Err(format!("Gallery page is missing {id}").into());
        }
        for ext in ["py", "rs"] {
            let source = examples.join(format!("{id}.{ext}"));
            if !source.is_file() {
                return Err(format!("Missing example {}", source.display()).into());
            }
        }
        let frames = pollster::block_on(scenes::build(id, async |name| {
            fs::read_to_string(public.join("gallery-data").join(name))
                .map_err(|err| format!("{name}: {err}"))
        }))
        .map_err(|err| format!("{id}: {err}"))?;
        // Dynamic geometry starts at t=0. A still render never advances the camera.
        let scene = frames.first().ok_or_else(|| format!("{id}: no scene"))?;
        let rgba =
            ImageRenderer::render_options(scene, &options).map_err(|err| format!("{id}: {err}"))?;
        let thumb = resize(&rgba, 240, 160, FilterType::Lanczos3);
        if thumb.pixels().all(|pixel| pixel == thumb.get_pixel(0, 0)) {
            return Err(format!("{id}: blank thumbnail").into());
        }
        let path = output.join(format!("{id}.webp"));
        thumb.save(&path)?;
        let bytes = fs::read(&path)?;
        println!("{id}: {} bytes", bytes.len());
        if !previews.insert(bytes) {
            return Err(format!("{id}: duplicate thumbnail").into());
        }
    }
    Ok(())
}
