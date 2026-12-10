//! One-way notebook transport endpoints. Decode first, then use the typed Viewer API.
use crate::{
    Animation, Scene, Viewer,
    protocol::{AnimationV2, ViewerCommand, ViewerCommandV2},
    utils::decode_notebook_payload,
};
use cosmol_viewer_core::scene::SceneV2;
#[cfg_attr(
    all(feature = "wasm", target_arch = "wasm32"),
    cosmol_viewer_derive::checked_wasm
)]
impl Viewer {
    /// Internal notebook startup: payload is not the public JS scene API.
    pub async fn open_notebook(canvas_id: String, payload: String) -> Result<Self, String> {
        let scene: cosmol_viewer_core::scene::Scene =
            decode_notebook_payload::<_, SceneV2>(&payload).map_err(|error| error.to_string())?;
        let viewer = Self::new(canvas_id, None)?;
        viewer.render(&Scene::from(scene)).await?;
        Ok(viewer)
    }
    /// Internal notebook animation startup, accepting the versioned transport envelope.
    pub async fn play_notebook(canvas_id: String, payload: String) -> Result<Self, String> {
        let animation: cosmol_viewer_core::scene::Animation =
            decode_notebook_payload::<_, AnimationV2>(&payload)
                .map_err(|error| error.to_string())?;
        let viewer = Self::new(canvas_id, None)?;
        viewer.play(&Animation::from(animation)).await?;
        Ok(viewer)
    }
    /// Internal one-way notebook command ingress. Ordinary JS callers use update directly.
    pub fn dispatch(&self, payload: String) -> Result<(), String> {
        let command: ViewerCommand = decode_notebook_payload::<_, ViewerCommandV2>(&payload)
            .map_err(|error| error.to_string())?;
        match command {
            ViewerCommand::UpdateScene { scene } => self.update(&Scene::from(scene)),
            ViewerCommand::CameraParameterLogging { enabled } => {
                self.camera_parameter_logging(enabled)
            }
            ViewerCommand::ShowFps { enabled } => self.show_fps(enabled),
            ViewerCommand::ShowCameraParameters { enabled } => self.show_camera_parameters(enabled),
            ViewerCommand::SetRenderOptions { options } => self.set_render_options(options),
        }
    }
}
