use super::showcase::{FullscreenButton, ViewerStatus};
use crate::component::Seo;
use dioxus::prelude::*;

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod player;

const SOURCE: &str =
    "https://github.com/cosmol-studio/COSMol-viewer/blob/main/cosmol_viewer/examples";

struct Entry {
    id: &'static str,
    title: &'static str,
    detail: &'static str,
}

const ENTRIES: &[Entry] = &[
    Entry {
        id: "flat_binding_site",
        title: "Inside the binding site",
        detail: "1IEP · Imatinib in a blue ribbon pocket, with flat lighting and depth cueing.",
    },
    Entry {
        id: "render_protein",
        title: "Rainbow backbone",
        detail: "6FI1 · Follow the protein sequence along a continuous cartoon ribbon.",
    },
    Entry {
        id: "flat_lighting",
        title: "Flat element colors",
        detail: "6FI1 · Gold carbon atoms and dark outlines under uniform ambient light.",
    },
    Entry {
        id: "protein_representation_panels",
        title: "Protein representations",
        detail: "1DB1 · Compare four views of the same 23 residues in blue.",
    },
    Entry {
        id: "protein_ligand",
        title: "Ligand close-up",
        detail: "6FI1 · A ball-and-stick ligand framed by the surrounding protein.",
    },
    Entry {
        id: "render_molecule_stick",
        title: "Bond geometry",
        detail: "6FI1 · A stick representation with element colors and visible bond orders.",
    },
    Entry {
        id: "protein_sticks",
        title: "Side chains",
        detail: "6FI1 · Locate selected side chains in an all-stick protein view.",
    },
    Entry {
        id: "render_molecule",
        title: "Ball and stick",
        detail: "6FI1 · Inspect atom positions and connectivity on a rotating ligand.",
    },
    Entry {
        id: "animation_dynamic_update",
        title: "Dynamic geometry",
        detail: "Six spheres change position, size and color as the scene updates.",
    },
];

#[component]
pub fn Gallery() -> Element {
    let mut index = use_signal(|| 0usize);
    let mut playing = use_signal(|| true);
    let mut panel = use_signal(|| 0usize);
    let mut hd = use_signal(|| false);
    let mut hovered = use_signal(|| false);
    let status = use_signal(|| ViewerStatus::Pending);
    let loaded = use_signal(|| None::<usize>);
    let i = index();
    let entry = &ENTRIES[i];
    let count = ENTRIES.len();
    let ready = loaded() == Some(i) && status() == ViewerStatus::Ready;
    let mut choose = move |next: usize| {
        playing.set(false);
        index.set(next);
    };
    let prev = (i + count - 1) % count;
    let next = (i + 1) % count;
    rsx! {
        Seo { title:"Interactive gallery | COSMol Viewer", description:"Explore protein structures, molecular surfaces and animated scenes in 3D, with Python and Rust examples for every view." }
        document::Link { rel:"stylesheet", href:asset!("/assets/collection.css") }
        main { role:"main", id:"gallery-stage", class:"collection",
            header { h1 { "Gallery" } p { "Drag to rotate · Scroll to zoom" } }
            div { class:"collection-grid",
                onmouseenter:move |_|hovered.set(true), onmouseleave:move |_|hovered.set(false),
                onkeydown:move |evt| match evt.key() {
                    Key::ArrowLeft => {evt.prevent_default();choose(prev);}
                    Key::ArrowRight => {evt.prevent_default();choose(next);}
                    _=>{}
                },
                div { class:"live-panel collection-view", id:"collection-panel",
                    canvas {
                        id:"collection-canvas", tabindex:"0", aria_label:"Interactive 3D molecular example",
                        "data-example": ready.then_some(entry.id),
                        onpointerdown:move |_| playing.set(false), onwheel:move |_| playing.set(false),
                        onmounted:move |_event:MountedEvent| {
                            #[cfg(all(target_arch = "wasm32", feature = "web"))]
                            {
                                use dioxus::web::WebEventExt;
                                use wasm_bindgen::JsCast;
                                if let Some(canvas)=_event.data().try_as_web_event() {
                                    spawn(player::run(canvas.unchecked_into(),index,playing,hovered,status,loaded,hd,panel));
                                }
                            }
                        }
                    }
                    if !ready {
                        div { class:"collection-preview", role:"status",
                            img { src:"/gallery-thumbs/{entry.id}.webp", alt:"" }
                            span { if status()==ViewerStatus::Failed {"Unable to load this scene. Select another example."} else {"Loading scene…"} }
                        }
                    }
                    div { class:"collection-controls",
                        button {aria_label:"Previous example",onclick:move |_|choose(prev),"←"}
                        button {id:"collection-play",aria_label:if playing() {"Pause slideshow"} else {"Play slideshow"}, onclick:move |_|playing.toggle(), if playing() {"Ⅱ"} else {"▶"} }
                        button {aria_label:"Next example",onclick:move |_|choose(next),"→"}
                        span { "{i+1} / {count}" }
                        button {
                            id: "collection-hd",
                            aria_label: "High definition",
                            aria_pressed: if hd() { "true" } else { "false" },
                            title: if hd() { "HD on · 2× SSAA + SMAA" } else { "Enable HD · 2× SSAA + SMAA" },
                            disabled: !ready,
                            onclick: move |_| hd.toggle(),
                            "HD"
                        }
                        FullscreenButton {id:"collection-fullscreen",label:"Enter fullscreen",disabled:!ready}
                    }
                }
                nav {class:"collection-rail",aria_label:"Gallery examples",
                    for (idx,item) in ENTRIES.iter().enumerate() {
                        button {key:"{item.id}", "data-id":item.id, aria_current:(idx==i).then_some("true"), onclick:move |_|choose(idx),
                            img {src:"/gallery-thumbs/{item.id}.webp",alt:"",width:"96",height:"64"}
                            span {"{item.title}"}
                        }
                    }
                }
            }
            if entry.id == "protein_representation_panels" {
                div {class:"collection-panels", role:"group", aria_label:"Protein representation",
                    for (n,label) in ["Alternate Cα", "All Cα", "Sticks", "Cartoon"].into_iter().enumerate() {
                        button {
                            aria_pressed: if panel()==n { "true" } else { "false" },
                            onclick:move |_| { playing.set(false); panel.set(n); },
                            "{label}"
                        }
                    }
                }
            }
            div {class:"collection-info",
                div { h2 {"{entry.title}"} p {"{entry.detail}"} }
                div {class:"collection-sources",
                    for (lang,ext) in [("Python","py"),("Rust","rs")] {
                        a {href:"{SOURCE}/{entry.id}.{ext}",target:"_blank",rel:"noopener noreferrer","{lang} source ↗"}
                    }
                }
            }
        }
    }
}
