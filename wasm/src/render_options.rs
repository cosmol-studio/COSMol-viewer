//! Typed browser dictionary; the renderer owns validation and semantics.
use crate::input::CheckedValue;
use serde::Deserialize;
use tsify::Tsify;
use wasm_bindgen::{JsCast, JsValue};

#[derive(Clone, Copy, Default, Deserialize, Tsify)]
#[serde(rename_all = "lowercase")]
pub enum PostAntialiasing {
    #[default]
    None,
    Smaa,
}

#[derive(Deserialize, Tsify)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct RenderOptions {
    #[tsify(optional)]
    render_scale: f32,
    #[tsify(optional)]
    post_antialiasing: PostAntialiasing,
}
impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            render_scale: 1.,
            post_antialiasing: PostAntialiasing::None,
        }
    }
}
impl CheckedValue for cosmol_viewer_core::RenderOptions {
    type Wire = RenderOptions;
    fn unwrap(value: Self::Wire) -> Self {
        Self {
            render_scale: value.render_scale,
            post_antialiasing: match value.post_antialiasing {
                PostAntialiasing::None => cosmol_viewer_core::PostAntialiasing::None,
                PostAntialiasing::Smaa => cosmol_viewer_core::PostAntialiasing::Smaa,
            },
        }
    }
    fn check_representation(value: &JsValue) -> Result<(), JsValue> {
        if value.is_null()
            || !value.is_object()
            || js_sys::Array::is_array(value)
            || js_sys::ArrayBuffer::is_view(value)
            || value.is_instance_of::<js_sys::Map>()
        {
            return Err(js_sys::TypeError::new("expected a render options object").into());
        }
        // serde-wasm-bindgen reads known struct properties directly, so Serde's
        // deny_unknown_fields alone cannot catch misspelled JS option names.
        for key in js_sys::Object::keys(value.unchecked_ref::<js_sys::Object>()) {
            if !matches!(
                key.as_string().as_deref(),
                Some("renderScale" | "postAntialiasing")
            ) {
                return Err(js_sys::TypeError::new("unknown render options property").into());
            }
        }
        Ok(())
    }
}
