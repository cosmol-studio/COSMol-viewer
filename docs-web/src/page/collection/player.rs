use super::{ENTRIES, ViewerStatus};
use cosmol_viewer::{PostAntialiasing, RenderOptions, Request, Scene, transport::ViewerTransport};
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;
use std::collections::HashMap;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{HtmlCanvasElement, Response, UrlSearchParams};

// Share the scene builders with the linked native examples.
#[path = "../../../../cosmol_viewer/examples/animation_dynamic_update.rs"]
mod animation_dynamic_update;
#[path = "../../../../cosmol_viewer/examples/flat_binding_site.rs"]
mod flat_binding_site;
#[path = "../../../../cosmol_viewer/examples/flat_lighting.rs"]
mod flat_lighting;
#[path = "../../../../cosmol_viewer/examples/protein_ligand.rs"]
mod protein_ligand;
#[path = "../../../../cosmol_viewer/examples/protein_representation_panels.rs"]
mod protein_representation_panels;
#[path = "../../../../cosmol_viewer/examples/protein_sticks.rs"]
mod protein_sticks;
#[path = "../../../../cosmol_viewer/examples/render_molecule.rs"]
mod render_molecule;
#[path = "../../../../cosmol_viewer/examples/render_molecule_stick.rs"]
mod render_molecule_stick;
#[path = "../../../../cosmol_viewer/examples/render_protein.rs"]
mod render_protein;

async fn data(name: &str) -> Result<String, JsValue> {
    let url = format!("/gallery-data/{name}");
    let response = JsFuture::from(web_sys::window().unwrap().fetch_with_str(&url))
        .await?
        .dyn_into::<Response>()?;
    if !response.ok() {
        return Err(JsValue::from_str(&url));
    }
    JsFuture::from(response.text()?)
        .await?
        .as_string()
        .ok_or_else(|| JsValue::from_str(&url))
}

async fn build(i: usize) -> Result<Vec<Scene>, JsValue> {
    if ENTRIES[i].id == "protein_representation_panels" {
        return protein_representation_panels::build_panels(include_str!(
            "../../../data/showcase/1db1-receptor.pdb"
        ))
        .map(Vec::from)
        .map_err(|e| JsValue::from_str(&e.to_string()));
    }
    match ENTRIES[i].id {
        "flat_binding_site" => flat_binding_site::build_scene(
            include_str!("../../../data/showcase/1iep-receptor.pdb"),
            include_str!("../../../data/showcase/imatinib-poses.sdf"),
        ),
        "render_protein" => render_protein::build_scene(&data("6fi1.cif").await?),
        "protein_ligand" => {
            protein_ligand::build_scene(&data("6fi1.cif").await?, &data("6fi1_ligand.sdf").await?)
        }
        "protein_sticks" => protein_sticks::build_scene(&data("6fi1.cif").await?),
        "render_molecule" => render_molecule::build_scene(&data("6fi1_ligand.sdf").await?),
        "render_molecule_stick" => {
            render_molecule_stick::build_scene(&data("6fi1_ligand.sdf").await?)
        }
        "flat_lighting" => flat_lighting::build_scene(&data("6fi1_ligand.sdf").await?),
        "animation_dynamic_update" => animation_dynamic_update::frame(0.),
        _ => return Err(JsValue::from_str("Unknown example")),
    }
    .map(|scene| vec![scene])
    .map_err(|e| JsValue::from_str(&e.to_string()))
}

fn quality(hd: bool) -> RenderOptions {
    RenderOptions {
        render_scale: if hd { 2.0 } else { 1.0 },
        post_antialiasing: PostAntialiasing::Smaa,
    }
}

pub(super) async fn run(
    canvas: HtmlCanvasElement,
    mut index: Signal<usize>,
    mut playing: Signal<bool>,
    hovered: Signal<bool>,
    mut status: Signal<ViewerStatus>,
    mut loaded: Signal<Option<usize>>,
    hd: Signal<bool>,
    panel: Signal<usize>,
) {
    let window = web_sys::window().unwrap();
    let doc = window.document().unwrap();
    let query =
        UrlSearchParams::new_with_str(&window.location().search().unwrap_or_default()).unwrap();
    if let Some(id) = query.get("example") {
        if let Some(i) = ENTRIES.iter().position(|item| item.id == id) {
            index.set(i);
            playing.set(false);
        }
    }
    let mut viewer: Option<(crate::gallery::Runner, ViewerTransport)> = None;
    let mut applied_hd = false;
    let mut cache = HashMap::new();
    let mut current = None;
    let mut shown_panel = 0;
    let mut elapsed = 0.;
    let mut animation_time = 0.;
    let mut last = js_sys::Date::now();
    let mut preloaded = false;
    loop {
        let i = index();
        let id = ENTRIES[i].id;
        let next = (i + 1) % ENTRIES.len();
        let dynamic = id == "animation_dynamic_update";
        let now = js_sys::Date::now();
        let dt = (now - last).clamp(0., 250.);
        last = now;
        if doc.hidden() {
            TimeoutFuture::new(250).await;
            continue;
        }
        if let Some((_, transport)) = &viewer {
            if hd() != applied_hd {
                applied_hd = hd();
                if let Err(err) = transport.send_request(Request::SetRenderOptions {
                    request_id: 0,
                    options: quality(applied_hd),
                }) {
                    crate::gallery::set_failed(status, JsValue::from_str(&err));
                    return;
                }
            }
        }
        if current != Some(i) {
            status.set(ViewerStatus::Pending);
            loaded.set(None);
            let result = async {
                if !cache.contains_key(&i) {
                    cache.insert(i, build(i).await?);
                }
                if index() != i {
                    return Ok(());
                }
                shown_panel = if cache[&i].len() > 1 { panel() } else { 0 };
                let scene = cache[&i][shown_panel].clone();
                if let Some((_, transport)) = &viewer {
                    transport
                        .send_request(Request::InitializeScene {
                            request_id: 0,
                            scene,
                            width: canvas.width() as f32,
                            height: canvas.height() as f32,
                        })
                        .map_err(|e| JsValue::from_str(&e.to_string()))?;
                } else {
                    viewer = Some(
                        crate::gallery::mount_collection(
                            canvas.clone(),
                            scene,
                            status,
                            quality(applied_hd),
                        )
                        .await?,
                    );
                }
                Ok::<(), JsValue>(())
            }
            .await;
            if index() != i {
                cache.remove(&i);
                continue;
            }
            current = Some(i);
            if let Err(e) = result {
                playing.set(false);
                crate::gallery::set_failed(status, e);
                continue;
            }
            cache.retain(|&k, _| k == i || k == next || (k + 1) % ENTRIES.len() == i);
            let _ = window.history().unwrap().replace_state_with_url(
                &JsValue::NULL,
                "",
                Some(&format!("/gallery?example={id}")),
            );
            if let Ok(Some(button)) =
                doc.query_selector(&format!(".collection-rail [data-id='{id}']"))
            {
                if let Some(rail) = button.parent_element() {
                    let rect = button.get_bounding_client_rect();
                    let area = rail.get_bounding_client_rect();
                    rail.set_scroll_top(
                        rail.scroll_top()
                            + (rect.top() - area.top() + (rect.height() - area.height()) / 2.)
                                as i32,
                    );
                    rail.set_scroll_left(
                        rail.scroll_left()
                            + (rect.left() - area.left() + (rect.width() - area.width()) / 2.)
                                as i32,
                    );
                }
            }
            elapsed = 0.;
            animation_time = 0.;
            preloaded = false;
            TimeoutFuture::new(60).await;
            if index() == i {
                loaded.set(Some(i));
                status.set(ViewerStatus::Ready);
            }
        } else if loaded() == Some(i) {
            if cache[&i].len() > 1 && panel() != shown_panel {
                // Keep the interactive camera while comparing representations.
                shown_panel = panel();
                if let Some((_, transport)) = &viewer {
                    if let Err(err) = transport.send_request(Request::UpdateScene {
                        request_id: 0,
                        scene: cache[&i][shown_panel].clone(),
                    }) {
                        crate::gallery::set_failed(status, JsValue::from_str(&err));
                        return;
                    }
                }
            }
            if dynamic {
                animation_time += dt;
                if let (Some((_, transport)), Ok(scene)) = (
                    &viewer,
                    animation_dynamic_update::frame((animation_time / 1000.) as f32),
                ) {
                    let _ = transport.send_request(Request::UpdateScene {
                        request_id: 0,
                        scene,
                    });
                }
            }
            if playing() && !hovered() {
                elapsed += dt;
                if elapsed >= 8000. {
                    index.set(next);
                    continue;
                }
                if elapsed > 1000. && !preloaded {
                    preloaded = true;
                    if !cache.contains_key(&next) {
                        if let Ok(scene) = build(next).await {
                            cache.insert(next, scene);
                        }
                    }
                }
            } else if !playing() {
                elapsed = 0.;
            }
        }
        TimeoutFuture::new(if dynamic { 33 } else { 80 }).await;
    }
}
