//! Browser handles over the existing core scene/animation models, not transport payloads.
#[cfg(all(feature = "wasm", target_arch = "wasm32"))]
use wasm_bindgen::prelude::wasm_bindgen;

use cosmol_viewer_core::scene::Scene as CoreScene;
use std::sync::{Arc, Mutex};

/// Reusable scene state. Cloned binding handles refer to the same scene.
#[derive(Clone)]
#[cfg_attr(all(feature = "wasm", target_arch = "wasm32"), wasm_bindgen)]
pub struct Scene {
    state: Arc<Mutex<CoreScene>>,
    #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
    sources: std::rc::Rc<
        std::cell::RefCell<
            cosmol_viewer_core::scene::SourceReferences<
                std::rc::Rc<crate::selection::ImportedSource>,
            >,
        >,
    >,
}

#[cfg(all(feature = "wasm", target_arch = "wasm32"))]
impl crate::input::NativeOutput for Scene {}

#[cfg_attr(
    all(feature = "wasm", target_arch = "wasm32"),
    cosmol_viewer_derive::checked_wasm
)]
impl Scene {
    #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
    pub fn recenter_on(
        &self,
        source: &crate::selection::ScientificInput,
    ) -> Result<(), wasm_bindgen::JsValue> {
        let source = source.import()?;
        match &source.native {
            crate::selection::NativeSource::Molecule(mol) => {
                self.state.lock().unwrap().recenter_on(mol)
            }
            crate::selection::NativeSource::Protein(protein) => {
                self.state.lock().unwrap().recenter_on(protein)
            }
        }
        .map_err(|e| js_sys::Error::new(&e.to_string()))?;
        Ok(())
    }
    pub fn new() -> Self {
        CoreScene::new().into()
    }
    /// Explicitly copy scene display state into an independent scene.
    pub fn clone_scene(&self) -> Self {
        let copy: Self = self.snapshot().into();
        #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
        {
            *copy.sources.borrow_mut() = self.sources.borrow().clone();
        }
        copy
    }
    pub fn recenter(&self, center: Vec<f32>) -> Result<(), String> {
        self.state.lock().unwrap().recenter(vector3(center)?);
        Ok(())
    }
    pub fn set_scale(&self, scale: f32) -> Result<(), String> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err("Scale must be finite and positive".into());
        }
        self.state.lock().unwrap().set_scale(scale);
        Ok(())
    }
    /// RGB components are bytes in the range 0..255.
    pub fn set_background_color(&self, color: Vec<u8>) -> Result<(), String> {
        self.state.lock().unwrap().set_background_color(rgb(color)?);
        Ok(())
    }
    pub fn set_transparent_background(&self, enabled: bool) {
        self.state
            .lock()
            .unwrap()
            .set_transparent_background(enabled);
    }
    pub fn set_zoom_disabled(&self, disabled: bool) {
        self.state.lock().unwrap().set_zoom_disabled(disabled);
    }
    pub fn set_auto_rotate(&self, enabled: bool, speed: f32) {
        self.state.lock().unwrap().set_auto_rotate(enabled, speed);
    }
    pub fn set_depth_cue(&self, enabled: bool) {
        self.state.lock().unwrap().set_depth_cue(enabled);
    }
    pub fn set_depth_cue_range(&self, start: f32, end: f32) -> Result<(), String> {
        if !(0.0..=1.0).contains(&start) || !(0.0..=1.0).contains(&end) || start >= end {
            return Err("Depth cue range must satisfy 0 <= start < end <= 1".into());
        }
        self.state.lock().unwrap().set_depth_cue_range(start, end);
        Ok(())
    }
    pub fn set_depth_cue_color(&self, color: Vec<u8>) -> Result<(), String> {
        self.state.lock().unwrap().set_depth_cue_color(rgb(color)?);
        Ok(())
    }
    /// Set camera-axis offsets from a fixed point in original scene coordinates.
    /// This replaces the fractional range without enabling depth cueing.
    pub fn set_depth_cue_relative_to(
        &self,
        point: Vec<f32>,
        start: f32,
        end: f32,
    ) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .set_depth_cue_relative_to(vector3(point)?, start, end)
            .map_err(|error| error.to_string())
    }
    pub fn use_black_background(&self) {
        self.state.lock().unwrap().use_black_background();
    }
    pub fn set_camera_view(
        &self,
        azimuth: f32,
        elevation: f32,
        roll: f32,
        distance: f32,
        target: Vec<f32>,
        fov: f32,
    ) -> Result<(), String> {
        self.state.lock().unwrap().set_camera_view(
            azimuth,
            elevation,
            roll,
            distance,
            vector3(target)?,
            fov,
        );
        Ok(())
    }
    /// Set parallel projection with optional vertical span in world units.
    pub fn set_orthographic(&self, enabled: bool, height: Option<f32>) -> Result<(), String> {
        self.state.lock().unwrap().set_orthographic(enabled, height)
    }
    pub fn rotate_camera(&self, azimuth_delta: f32, elevation_delta: f32, roll_delta: f32) {
        self.state
            .lock()
            .unwrap()
            .rotate_camera(azimuth_delta, elevation_delta, roll_delta);
    }
    pub fn set_camera_distance(&self, distance: f32) {
        self.state.lock().unwrap().set_camera_distance(distance);
    }
    pub fn set_camera_target(&self, target: Vec<f32>) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .set_camera_target(vector3(target)?);
        Ok(())
    }
    pub fn set_camera_fov(&self, fov: f32) {
        self.state.lock().unwrap().set_camera_fov(fov);
    }
    pub fn set_lighting(
        &self,
        ambient: f32,
        diffuse: f32,
        specular: f32,
        intensity: f32,
        color: Vec<u8>,
    ) -> Result<(), String> {
        let color = cosmol_viewer_core::utils::Color::from(rgb(color)?).0;
        self.state
            .lock()
            .unwrap()
            .set_lighting(ambient, diffuse, specular, intensity, color);
        Ok(())
    }
    pub fn set_light_intensity(&self, intensity: f32) {
        self.state.lock().unwrap().set_light_intensity(intensity);
    }
    pub fn set_ambient_light(&self, intensity: f32) {
        self.state.lock().unwrap().set_ambient_light(intensity);
    }
    pub fn set_light_color(&self, color: Vec<u8>) -> Result<(), String> {
        self.state.lock().unwrap().set_light_color(rgb(color)?);
        Ok(())
    }
    pub fn remove_shape(&self, id: String) -> Result<(), String> {
        self.state
            .lock()
            .unwrap()
            .remove_shape(&id)
            .map_err(|error| error.to_string())?;
        #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
        self.sources.borrow_mut().remove(&id);
        Ok(())
    }
    pub fn merge_shapes(&self, other: &Scene) {
        // Snapshot first: merging a scene with itself must not lock it twice.
        #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
        let sources = other.sources.borrow().clone();
        let other = other.snapshot();
        self.state.lock().unwrap().merge_shapes(&other);
        #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
        self.sources.borrow_mut().merge(&sources);
    }
    pub fn shape_count(&self) -> usize {
        let scene = self.state.lock().unwrap();
        scene.named_shapes.len() + scene.unnamed_shapes.len()
    }
    /// Inspect display state; this serialization is not needed for render/update.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(&*self.state.lock().unwrap()).map_err(|error| error.to_string())
    }
}

impl Scene {
    pub(crate) fn snapshot(&self) -> CoreScene {
        self.state.lock().unwrap().clone()
    }
    pub(crate) fn snapshot_for_render(&self) -> CoreScene {
        let mut scene = self.snapshot();
        scene.prepare_for_wasm();
        scene
    }
}
impl From<CoreScene> for Scene {
    fn from(scene: CoreScene) -> Self {
        Self {
            state: Arc::new(Mutex::new(scene)),
            #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
            sources: Default::default(),
        }
    }
}
impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) fn vector3(values: Vec<f32>) -> Result<[f32; 3], String> {
    let values: [f32; 3] = values
        .try_into()
        .map_err(|_| "Expected three coordinates".to_string())?;
    if !values.iter().all(|value| value.is_finite()) {
        return Err("Coordinates must be finite".into());
    }
    Ok(values)
}
pub(crate) fn rgb(values: Vec<u8>) -> Result<[u8; 3], String> {
    values
        .try_into()
        .map_err(|_| "Expected three RGB components".into())
}

#[cfg(all(feature = "wasm", target_arch = "wasm32"))]
#[wasm_bindgen]
impl Scene {
    /// Toggle Multishadow ambient occlusion. Directions default to 32 (range 8 to 64).
    #[wasm_bindgen(js_name = setMultishadow)]
    pub fn set_multishadow(
        &self,
        enabled: tsify::Ts<crate::input::BoolInput>,
        directions: Option<tsify::Ts<crate::input::ByteInput>>,
    ) -> Result<(), wasm_bindgen::JsValue> {
        use crate::input::read;
        use cosmol_viewer_core::scene::Multishadow;

        let enabled = read::<bool>(enabled)?;
        let settings = directions.map(read::<u8>).transpose()?.map_or_else(
            Multishadow::default,
            |directions| Multishadow { directions },
        );
        self.state
            .lock()
            .unwrap()
            .set_multishadow(enabled.then_some(settings))
            .map_err(|error| js_sys::RangeError::new(&error.to_string()).into())
    }

    /// Enable scene-wide depth outlines. The default line is black and one logical
    /// pixel wide. The viewer accounts for display scale.
    #[wasm_bindgen(js_name = setSilhouettes)]
    pub fn set_silhouettes(
        &self,
        enabled: tsify::Ts<crate::input::BoolInput>,
        color: Option<tsify::Ts<crate::input::BytesInput>>,
        width: Option<tsify::Ts<crate::input::FloatInput>>,
        depth_jump: Option<tsify::Ts<crate::input::FloatInput>>,
    ) -> Result<(), wasm_bindgen::JsValue> {
        use crate::input::read;
        use cosmol_viewer_core::{scene::Silhouettes, utils::Color};

        let enabled = read::<bool>(enabled)?;
        let mut settings = Silhouettes::default();
        if let Some(color) = color {
            let rgb =
                rgb(read::<Vec<u8>>(color)?).map_err(|error| js_sys::RangeError::new(&error))?;
            settings.color = Color::from(rgb).into();
        }
        settings.width = width
            .map(read::<f32>)
            .transpose()?
            .unwrap_or(settings.width);
        settings.depth_jump = depth_jump
            .map(read::<f32>)
            .transpose()?
            .unwrap_or(settings.depth_jump);
        self.state
            .lock()
            .unwrap()
            .set_silhouettes(enabled.then_some(settings))
            .map_err(|error| js_sys::RangeError::new(&error.to_string()).into())
    }

    #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
    pub fn add(
        &self,
        item: &crate::selection::SceneInput,
        style: Option<crate::selection::StyleInput>,
    ) -> Result<(), wasm_bindgen::JsValue> {
        let style = style.as_ref().map(|s| s.display_style()).transpose()?;
        let source = item.with_native(|item| {
            match style {
                Some(style) => self.state.lock().unwrap().add((item, style)),
                None => self.state.lock().unwrap().add(item),
            }
            .map_err(|e| wasm_bindgen::JsValue::from(js_sys::Error::new(&e.to_string())))
        })?;
        self.sources.borrow_mut().add(source);
        Ok(())
    }
    #[cfg(all(feature = "wasm", target_arch = "wasm32"))]
    pub fn set(
        &self,
        name: tsify::Ts<<String as crate::input::CheckedValue>::Wire>,
        item: &crate::selection::SceneInput,
        style: Option<crate::selection::StyleInput>,
    ) -> Result<(), wasm_bindgen::JsValue> {
        let name = crate::input::read::<String>(name)?;
        let style = style.as_ref().map(|s| s.display_style()).transpose()?;
        let source = item.with_native(|item| {
            match style {
                Some(style) => self.state.lock().unwrap().set(&name, (item, style)),
                None => self.state.lock().unwrap().set(&name, item),
            }
            .map_err(|e| wasm_bindgen::JsValue::from(js_sys::Error::new(&e.to_string())))
        })?;
        self.sources.borrow_mut().set(&name, source);
        Ok(())
    }

    /// Set the element palette for subsequent molecular displays.
    /// Use MoleculeColors.default() to restore the built-in palette.
    #[wasm_bindgen(js_name = setMoleculePalette)]
    pub fn set_molecule_palette(
        &self,
        colors: &crate::styles::MoleculeColors,
    ) -> Result<(), wasm_bindgen::JsValue> {
        self.state
            .lock()
            .unwrap()
            .set_molecule_palette(&colors.inner)
            .map_err(|e| js_sys::RangeError::new(&e.to_string()).into())
    }
}

#[cfg(not(all(feature = "wasm", target_arch = "wasm32")))]
impl Scene {
    pub fn add(
        &self,
        item: impl cosmol_viewer_core::display::SceneItem,
    ) -> Result<(), cosmol_viewer_core::display::DisplayError> {
        self.state.lock().unwrap().add(item)
    }
    pub fn set(
        &self,
        name: impl Into<String>,
        item: impl cosmol_viewer_core::display::SceneItem,
    ) -> Result<(), cosmol_viewer_core::display::DisplayError> {
        self.state.lock().unwrap().set(name, item)
    }
}
