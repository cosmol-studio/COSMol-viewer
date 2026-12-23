use dioxus::prelude::*;

use crate::{
    component::{MDI_OPEN_IN_NEW, MdiIcon, VersionSwitch},
    route::Route,
};

#[component]
pub fn Navbar() -> Element {
    let current = use_route::<Route>();
    let is_javascript = current.metadata().binding == "javascript";

    rsx! {
        header {
            class: "docs-masthead",
            nav {
                class: "docs-masthead-inner",
                aria_label: "Main navigation",
                Link {
                    class: "docs-brand",
                    to: Route::Home {},
                    "COSMol Viewer"
                    span { class: "docs-brand-badge", "DOCS" }
                }
                div { class: "docs-language-switch", role: "group", aria_label: "Documentation language",
                    for (binding, label) in [("python", "Python"), ("javascript", "JavaScript")] {
                        {
                            let counterpart = current.counterpart(binding);
                            let missing_topic = counterpart.is_none();
                            let target = counterpart.unwrap_or_else(|| if binding == "python" { Route::Python {} } else { Route::JavaScript { fragment: String::new() } });
                            rsx! { a {
                                class: if current.metadata().binding == binding { "docs-language-option is-active" } else { "docs-language-option" },
                                href: target.path(),
                                aria_current: if current.metadata().binding == binding { Some("page") } else { None },
                                title: if missing_topic { Some("Open this language's documentation overview; this topic is not yet available") } else { None },
                                "{label}"
                            } }
                        }
                    }
                }
                VersionSwitch {}
                div {
                    class: "docs-top-links",
                    a { href: "/gallery", "Gallery" }
                    Link { to: Route::SearchPage { q: String::new(), fragment: String::new() }, "Search" }
                    Link { to: if is_javascript { Route::JavaScript { fragment: String::new() } } else { Route::Python {} }, "Guides" }
                    Link { to: if is_javascript { Route::JavaScriptApi { fragment: String::new() } } else { Route::Api { fragment: String::new() } }, "API reference" }
                    a {
                        class: "docs-top-secondary",
                        href: "https://github.com/cosmol-studio/COSMol-viewer",
                        target: "_blank",
                        rel: "noreferrer",
                        "GitHub"
                        MdiIcon { size: 13, path: MDI_OPEN_IN_NEW }
                    }
                }
            }
        }
        SuspenseBoundary {
            fallback: |_| rsx! {
                main { class: "grid min-h-[calc(100vh-74px)] place-items-center bg-[#071426] px-6 pt-[74px] font-sans text-[#e8edf5]", span { class: "text-sm font-semibold text-[#91a1b5]", "Loading documentation" } }
            },
            Outlet::<Route> {}
        }
        footer {
            class: "border-t border-white/8 bg-[#081321] px-6 py-5 font-sans text-xs text-[#718299] max-[640px]:px-3.5",
            div {
                class: "mx-auto flex w-full max-w-6xl flex-wrap items-center gap-x-5 gap-y-2",
                span { class: "font-semibold text-[#9caabd]", "COSMol Viewer documentation" }
                nav { class: "cosmol_viewer-project-links flex flex-wrap gap-x-5 gap-y-2", aria_label: "Project and Rust crates",
                    for (label, href) in [
                        ("GitHub", "https://github.com/cosmol-studio/COSMol-viewer"),
                        ("Python package", "https://pypi.org/project/cosmol-viewer/"),
                        ("cosmol_viewer", "https://crates.io/crates/cosmol_viewer"),
                        ("cosmol_viewer_core", "https://crates.io/crates/cosmol_viewer_core"),
                        ("Rust API", "https://docs.rs/cosmol_viewer/latest/cosmol_viewer/"),
                        ("Documentation", "/"),
                        ("COSMol Dock Online", "https://platform.cosmol.net/"),
                        ("Web tools", "https://tools.cosmol.org/"),
                    ] {
                        a { class: "text-[#7ab5ff] no-underline hover:text-white", href, target: "_blank", rel: "noreferrer", "{label}" }
                    }
                }
            }
        }
    }
}
