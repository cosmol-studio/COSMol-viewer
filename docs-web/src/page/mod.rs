mod home;
mod collection;
pub(crate) use collection::Gallery;
mod python;
pub(crate) mod showcase;

pub(crate) use home::Home;
include!(concat!(env!("OUT_DIR"), "/sphinx_exports.rs"));
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod anchor;
