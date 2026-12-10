mod shader;
pub mod surface;
#[cfg(not(target_arch = "wasm32"))]
use crate::egui::IconData;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    cell::{Cell, RefCell},
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use thiserror::Error;

pub mod binding_contract;
pub mod display;
pub mod parser;
mod render_options;
pub use render_options::{PostAntialiasing, RenderOptions};
pub mod selection;
pub mod styles;
pub mod transport;
use transport::RendererTransport;
#[cfg(not(target_arch = "wasm32"))]
use transport::ViewerTransport;
#[cfg(not(target_arch = "wasm32"))]
static RENDER_REGISTERED: AtomicBool = AtomicBool::new(false);
pub mod utils;
pub use crate::utils::RenderQuality;
pub use eframe;
use eframe::egui::{self, Ui};
#[cfg(not(target_arch = "wasm32"))]
pub use shader::{ImageBackground, ImageRenderer};
#[cfg(not(target_arch = "wasm32"))]
mod image_export;
#[cfg(not(target_arch = "wasm32"))]
pub use image_export::{Antialiasing, ImageOptions};

use eframe::egui::{Color32, Stroke, UserData, ViewportCommand};

use shader::Canvas;

use crate::scene::Animation;
pub use crate::utils::{Logger, RustLogger, Shape};
pub mod shapes;
use crate::scene::Scene;

pub mod scene;
#[cfg(not(target_arch = "wasm32"))]
use image::{ImageBuffer, Rgba};

#[derive(serde::Serialize, serde::Deserialize)]
#[doc(hidden)]
// Native senders can borrow scenes during serialization; receivers own them.
pub enum Request<SceneData = Scene> {
    InitializeScene {
        request_id: u64,
        scene: SceneData,
        width: f32,
        height: f32,
    },
    InitializeAnimation {
        request_id: u64,
        animation: Animation,
        width: f32,
        height: f32,
    },
    UpdateScene {
        request_id: u64,
        scene: SceneData,
    },
    TakeScreenshot {
        request_id: u64,
    },
    CameraParameterLogging {
        request_id: u64,
        enabled: bool,
    },
    ShowFps {
        request_id: u64,
        enabled: bool,
    },
    ShowCameraParameters {
        request_id: u64,
        enabled: bool,
    },
    SetRenderOptions {
        request_id: u64,
        options: RenderOptions,
    },
    #[cfg(not(target_arch = "wasm32"))]
    Close,
}

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[doc(hidden)]
pub enum Feedback {
    Ready {
        pid: u32,
    },
    /// App construction completed, not frame presentation.
    Initialized {
        request_id: u64,
    },
    Applied {
        request_id: u64,
    },
    Closed,
    ScreenshotTaken {
        request_id: u64,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
}
#[cfg(not(target_arch = "wasm32"))]
pub fn register_render() {
    RENDER_REGISTERED.store(true, Ordering::Relaxed);

    let args: Vec<_> = std::env::args().collect();
    let child_index = args.iter().position(|a| a == "--child");
    if child_index.is_none() {
        return;
    }
    let name = args
        .get(child_index.unwrap() + 1)
        .expect("missing service name");
    run_render_child(name).unwrap();
    std::process::exit(0);
}

/// Runs the native rendering child on this thread using an existing IPC service.
/// Call this from a dedicated executable's main thread, not from the producer.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_render_child(name: &str) -> eframe::Result<()> {
    #[cfg(windows)]
    let transport = {
        let directory = std::env::var_os(transport::IPC_DIRECTORY);
        let config = directory
            .as_deref()
            .map(|path| transport::ipc_config(std::path::Path::new(path)))
            .transpose()
            .map_err(|err| eframe::Error::AppCreation(Box::new(err)))?;
        RendererTransport::connect_with_config(name, config.as_ref())
    };
    #[cfg(not(windows))]
    let transport = RendererTransport::connect(name);
    transport
        .send_feedback(Feedback::Ready {
            pid: std::process::id(),
        })
        .unwrap();
    let request = loop {
        if let Some(request) = transport.try_request().unwrap() {
            break request;
        }
        thread::sleep(Duration::from_millis(2));
    };
    let (width, height) = match &request {
        Request::InitializeScene { width, height, .. }
        | Request::InitializeAnimation { width, height, .. } => (*width, *height),
        Request::Close => return Ok(()),
        Request::UpdateScene { .. } => panic!("expected initialization request"),
        Request::TakeScreenshot { .. } => panic!("expected initialization request"),
        Request::CameraParameterLogging { .. } => panic!("expected initialization request"),
        Request::ShowFps { .. }
        | Request::ShowCameraParameters { .. }
        | Request::SetRenderOptions { .. } => {
            panic!("expected initialization request")
        }
    };
    eframe::run_native(
        "cosmol_viewer",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([width, height])
                .with_icon(load_icon()),
            depth_buffer: native_depth_buffer(),
            multisampling: native_multisampling(),
            renderer: eframe::Renderer::Glow,
            glow_options: native_glow_options(),
            ..Default::default()
        },
        Box::new(move |cc| {
            Ok(Box::new(App::from_request(
                cc, request, RustLogger, transport,
            )))
        }),
    )
}

pub const BUILD_ID: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    "_",
    compile_time::datetime_str!()
);

pub struct App<L: Logger> {
    transport: Option<RendererTransport>,
    canvas: Canvas<L>,
    _gl: Option<Arc<eframe::glow::Context>>,
    pub ctx: egui::Context,
    screenshot_requested: Option<u64>,
    screenshot_in_flight: bool,
    _logger: L,
}

impl<L: Logger> App<L> {
    /// Configure interactive quality independently of scene and animation updates.
    pub fn set_render_options(&mut self, options: RenderOptions) -> Result<(), String> {
        self.canvas.set_render_options(options)?;
        self.ctx.request_repaint();
        Ok(())
    }
    pub fn new(cc: &eframe::CreationContext<'_>, scene: &Scene, logger: L) -> Self {
        logger.log("Creating new viewer app...");
        let gl = cc.gl.clone();
        let canvas = Canvas::new(gl.as_ref().unwrap().clone(), scene, logger).unwrap();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(get_proc_address) = &cc.get_proc_address {
            unsafe {
                canvas.set_sample_mask(get_proc_address(c"glSampleMaski"));
            }
        }
        App {
            transport: None,
            _gl: gl,
            canvas,
            ctx: cc.egui_ctx.clone(),
            screenshot_requested: None,
            screenshot_in_flight: false,
            _logger: logger,
        }
    }

    pub fn new_play(cc: &eframe::CreationContext<'_>, animation: Animation, logger: L) -> Self {
        logger.log("Creating new viewer app...");
        let gl = cc.gl.clone();
        let canvas = Canvas::new_play(gl.as_ref().unwrap().clone(), animation, logger).unwrap();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(get_proc_address) = &cc.get_proc_address {
            unsafe {
                canvas.set_sample_mask(get_proc_address(c"glSampleMaski"));
            }
        }
        App {
            transport: None,
            _gl: gl,
            canvas,
            ctx: cc.egui_ctx.clone(),
            screenshot_requested: None,
            screenshot_in_flight: false,
            _logger: logger,
        }
    }

    /// Give eframe exclusive App ownership; clients communicate through messages.
    #[doc(hidden)]
    pub fn from_request(
        cc: &eframe::CreationContext<'_>,
        request: Request,
        logger: L,
        transport: RendererTransport,
    ) -> Self {
        let (mut app, request_id) = match request {
            Request::InitializeScene {
                request_id, scene, ..
            } => (Self::new(cc, &scene, logger), request_id),
            Request::InitializeAnimation {
                request_id,
                animation,
                ..
            } => (Self::new_play(cc, animation, logger), request_id),
            _ => panic!("expected initialization request"),
        };
        transport
            .send_feedback(Feedback::Initialized { request_id })
            .unwrap();
        app.attach_transport(transport);
        app
    }

    /// Attach the rendering endpoint; no viewer shares or locks the App.
    pub fn attach_transport(&mut self, transport: RendererTransport) {
        transport.attach_repaint(self.ctx.clone());
        self.transport = Some(transport);
    }
}

fn color_image_to_rgba_bytes(image: &egui::ColorImage) -> Vec<u8> {
    image.pixels.iter().flat_map(|c| c.to_array()).collect()
}

impl<L: Logger> eframe::App for App<L> {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if let Some(transport) = &self.transport {
            for _ in 0..4 {
                // A screenshot is a FIFO barrier. Do not overwrite its ID or
                // apply later scene updates until its frame has been captured.
                if self.screenshot_in_flight {
                    break;
                }
                let Some(request) = transport.try_request().unwrap() else {
                    break;
                };
                match request {
                    Request::UpdateScene { request_id, scene } => {
                        self.canvas.update_scene(&scene);
                        transport
                            .send_feedback(Feedback::Applied { request_id })
                            .unwrap();
                    }
                    Request::TakeScreenshot { request_id } => {
                        self.screenshot_requested = Some(request_id);
                        self.screenshot_in_flight = true;
                    }
                    Request::SetRenderOptions {
                        request_id,
                        options,
                    } => {
                        self.canvas
                            .set_render_options(options)
                            .expect("validated render options");
                        transport
                            .send_feedback(Feedback::Applied { request_id })
                            .unwrap();
                    }
                    Request::CameraParameterLogging {
                        request_id,
                        enabled,
                    } => {
                        self.canvas.camera_parameter_logging(enabled);
                        transport
                            .send_feedback(Feedback::Applied { request_id })
                            .unwrap();
                    }
                    Request::ShowFps {
                        request_id,
                        enabled,
                    } => {
                        self.canvas.show_fps(enabled);
                        transport
                            .send_feedback(Feedback::Applied { request_id })
                            .unwrap();
                    }
                    Request::ShowCameraParameters {
                        request_id,
                        enabled,
                    } => {
                        self.canvas.show_camera_parameters(enabled);
                        transport
                            .send_feedback(Feedback::Applied { request_id })
                            .unwrap();
                    }
                    Request::InitializeScene {
                        request_id, scene, ..
                    } => {
                        self.canvas.render_scene(&scene);
                        transport
                            .send_feedback(Feedback::Applied { request_id })
                            .unwrap();
                    }
                    Request::InitializeAnimation {
                        request_id,
                        animation,
                        ..
                    } => {
                        self.canvas.play_animation(animation);
                        transport
                            .send_feedback(Feedback::Applied { request_id })
                            .unwrap();
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    Request::Close => {
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                        return;
                    }
                }
                // Drain batches larger than the per-frame budget without relying
                // on continuous browser polling.
                ui.ctx().request_repaint();
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        egui_extras::install_image_loaders(ui);
        let panel_fill = if self.canvas.transparent_background() {
            Color32::TRANSPARENT
        } else {
            Color32::from_rgb(48, 48, 48)
        };
        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(panel_fill)
                    .inner_margin(0.0)
                    .outer_margin(0.0)
                    .stroke(Stroke::new(0.0, Color32::from_rgb(30, 200, 30))),
            )
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(ui.available_height());

                self.canvas.custom_painting(ui);
                if let Some(request_id) = self.screenshot_requested.take() {
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::Screenshot(UserData::new(request_id)));
                }

                let screenshot = ui.ctx().input(|i| {
                    i.events
                        .iter()
                        .filter_map(|e| {
                            if let egui::Event::Screenshot {
                                image, user_data, ..
                            } = e
                            {
                                let request_id = *user_data.data.as_ref()?.downcast_ref::<u64>()?;
                                Some((request_id, image.clone()))
                            } else {
                                None
                            }
                        })
                        .next_back()
                });

                if let Some((request_id, image)) = screenshot {
                    self.screenshot_in_flight = false;
                    if let Some(transport) = &self.transport {
                        transport
                            .send_feedback(Feedback::ScreenshotTaken {
                                request_id,
                                width: image.size[0] as u32,
                                height: image.size[1] as u32,
                                rgba: color_image_to_rgba_bytes(&image),
                            })
                            .unwrap();
                        // Resume commands that were queued behind this capture.
                        ui.ctx().request_repaint();
                    }
                }
            });
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        if let Some(gl) = gl {
            self.canvas.release_render_effects(gl);
        }
        if let Some(transport) = &self.transport {
            let _ = transport.send_feedback(Feedback::Closed);
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.canvas.transparent_background() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            egui::Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct NativeGuiViewer {
    child: RefCell<ChildGuard>,
    transport: ViewerTransport,
    request_id: Rc<Cell<u64>>,
    closed: Cell<bool>,
    // Drop the child and IPC endpoints before removing the session directory.
    #[cfg(windows)]
    _ipc_directory: transport::IpcDirectory,
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for NativeGuiViewer {
    fn drop(&mut self) {
        let child = &mut self.child.get_mut().0;
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        let _ = self.transport.send_request(Request::<Scene>::Close);
        // A window close may already be under way even if the request could not
        // be sent. Give the child time to release its IPC handles before killing it.
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && matches!(child.try_wait(), Ok(None)) {
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[derive(Error, Debug)]
pub enum RenderError {
    #[error("Call cosmol_viewer_core::register_render() at the start of main()")]
    NotRegistered,
    #[error("No frames provided")]
    NoFramesProvided,
    #[error("Timeout waiting for App to initialize")]
    InitializationTimeout,
    #[error("Failed to launch native viewer: {0}")]
    Spawn(#[from] std::io::Error),
}

#[derive(Error, Debug)]
pub enum ImageError {
    #[error("closed")]
    Closed,
    #[error("other: {0}")]
    Other(String),
}

#[cfg(not(target_arch = "wasm32"))]
struct ChildGuard(Child);
#[cfg(not(target_arch = "wasm32"))]
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}
#[cfg(not(target_arch = "wasm32"))]
const TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(not(target_arch = "wasm32"))]
fn wait_for_exit_or_input(
    child: &mut Child,
    input: &std::sync::mpsc::Receiver<std::io::Result<()>>,
) -> std::io::Result<()> {
    wait_for_exit_or_input_with_wait(child, input, |duration| {
        thread::sleep(duration);
        Ok(())
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn wait_for_exit_or_input_with_wait<E: From<std::io::Error>>(
    child: &mut Child,
    input: &std::sync::mpsc::Receiver<std::io::Result<()>>,
    mut wait: impl FnMut(Duration) -> Result<(), E>,
) -> Result<(), E> {
    use std::{io, sync::mpsc::TryRecvError};

    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!("Viewer process exited with {status}")).into())
            };
        }

        match input.try_recv() {
            Ok(result) => return result.map_err(E::from),
            Err(TryRecvError::Empty) => wait(Duration::from_millis(20))?,
            Err(TryRecvError::Disconnected) => {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "Viewer console input thread disconnected",
                )
                .into());
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn wait_event(transport: &ViewerTransport, child: &mut ChildGuard) -> Feedback {
    let start = Instant::now();
    loop {
        if let Some(feedback) = transport.try_feedback().unwrap() {
            return feedback;
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            // panic!(format!("viewer exited before feedback: {status}"));
            panic!("viewer exited before feedback: {status}");
        }
        if start.elapsed() > TIMEOUT {
            panic!("feedback timeout");
        }
        thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl NativeGuiViewer {
    pub fn new() -> Result<Self, RenderError> {
        if !RENDER_REGISTERED.load(Ordering::Relaxed) {
            return Err(RenderError::NotRegistered);
        }

        Self::new_with_executable(std::env::current_exe()?)
    }

    /// Starts a dedicated renderer executable. Unlike `new`, this does not
    /// re-enter the producer's main function and needs no `register_render` call.
    pub fn new_with_executable(
        executable: impl AsRef<std::path::Path>,
    ) -> Result<Self, RenderError> {
        let name = format!(
            "cosmol-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let mut command = Command::new(executable.as_ref());
        command.args(["--child", &name]).stdin(Stdio::null());
        #[cfg(windows)]
        let ipc_directory = transport::IpcDirectory::new(&name)?;
        #[cfg(windows)]
        let transport = {
            command.env(transport::IPC_DIRECTORY, ipc_directory.path());
            let config = transport::ipc_config(ipc_directory.path())?;
            ViewerTransport::connect_with_config(&name, Some(&config))
        };
        #[cfg(not(windows))]
        let transport = ViewerTransport::connect(&name);
        let mut child = ChildGuard(command.spawn()?);
        let pid = match wait_event(&transport, &mut child) {
            Feedback::Ready { pid } => pid,
            other => panic!("expected Ready, received {other:?}"),
        };
        assert_eq!(
            pid,
            child.0.id(),
            "renderer must be the direct child process"
        );
        eprintln!(
            "iceoryx2: producer PID {} -> viewer PID {}",
            std::process::id(),
            pid
        );
        Ok(Self {
            child: RefCell::new(child),
            transport,
            request_id: Rc::new(Cell::new(0)),
            closed: Cell::new(false),
            #[cfg(windows)]
            _ipc_directory: ipc_directory,
        })
    }

    pub fn show(scene: &Scene, width: f32, height: f32) -> Result<Self, RenderError> {
        Self::show_with_quality(scene, width, height, RenderQuality::Medium)
    }

    pub fn show_with_quality(
        scene: &Scene,
        width: f32,
        height: f32,
        quality: RenderQuality,
    ) -> Result<Self, RenderError> {
        Self::new()?.initialize_scene(scene, width, height)
    }

    /// Renders a scene in a dedicated executable without registering the producer.
    pub fn show_with_executable(
        scene: &Scene,
        width: f32,
        height: f32,
        executable: impl AsRef<std::path::Path>,
    ) -> Result<Self, RenderError> {
        Self::new_with_executable(executable)?.initialize_scene(scene, width, height)
    }

    fn initialize_scene(
        mut self,
        scene: &Scene,
        width: f32,
        height: f32,
    ) -> Result<Self, RenderError> {
        self.transport
            .send_request(Request::InitializeScene {
                request_id: 0,
                scene,
                width,
                height,
            })
            .unwrap();
        assert_eq!(
            wait_event(&self.transport, self.child.get_mut()),
            Feedback::Initialized { request_id: 0 }
        );
        Ok(self)
    }

    /// Nonblocking child-process status check for dynamic update loops.
    /// Does not read console input or terminate the producer process.
    pub fn is_open(&self) -> bool {
        if self.closed.get() {
            return false;
        }
        if self
            .child
            .borrow_mut()
            .0
            .try_wait()
            .expect("Failed to check viewer process status")
            .is_some()
        {
            self.closed.set(true);
            return false;
        }
        true
    }

    /// Keeps the viewer alive until console input completes or its child exits.
    ///
    /// Prints an exit prompt and blocks until Enter is pressed, stdin reaches EOF,
    /// or the viewer process exits. A successful child exit returns `Ok(())`;
    /// an unsuccessful exit or an I/O failure returns an error.
    ///
    /// This consumes the viewer. When console input completes, the child receives
    /// a close request before it is reaped. If the child exits before console input,
    /// the input thread may remain blocked until input arrives or the parent exits.
    pub fn keep_alive(mut self) -> std::io::Result<()> {
        self.keep_alive_impl(wait_for_exit_or_input)
    }

    /// Like `keep_alive`, but delegates each short idle wait to the caller.
    /// Bindings can release their runtime lock and check for interruptions here.
    #[doc(hidden)]
    pub fn keep_alive_with_wait<E: From<std::io::Error>>(
        mut self,
        wait: impl FnMut(Duration) -> Result<(), E>,
    ) -> Result<(), E> {
        self.keep_alive_impl(|child, input| wait_for_exit_or_input_with_wait(child, input, wait))
    }

    fn keep_alive_impl<E: From<std::io::Error>>(
        &mut self,
        wait: impl FnOnce(&mut Child, &std::sync::mpsc::Receiver<std::io::Result<()>>) -> Result<(), E>,
    ) -> Result<(), E> {
        use std::io::{self, Write};

        println!("Press Enter to exit...");
        io::stdout().flush()?;

        let (input_tx, input_rx) = std::sync::mpsc::channel();
        thread::Builder::new()
            .name("cosmol-viewer-console-input".into())
            .spawn(move || {
                let result = io::stdin().read_line(&mut String::new()).map(|_| ());
                let _ = input_tx.send(result);
            })?;

        wait(&mut self.child.get_mut().0, &input_rx)
    }

    pub fn update(&self, scene: &Scene) {
        self.apply_request(|request_id| Request::UpdateScene { request_id, scene });
    }

    fn apply_request<'a>(&self, request: impl FnOnce(u64) -> Request<&'a Scene>) {
        if !self.is_open() {
            return;
        }
        while let Some(event) = self.transport.try_feedback().unwrap() {
            if event == Feedback::Closed {
                self.closed.set(true);
                return;
            }
        }
        let request_id = self.request_id.get() + 1;
        self.request_id.set(request_id);
        if let Err(error) = self.transport.send_request(request(request_id)) {
            // The child can exit between the status check and sending.
            if !self.is_open() {
                return;
            }
            panic!("Failed to send viewer request: {error}");
        }
        let start = Instant::now();
        loop {
            if let Some(event) = self.transport.try_feedback().unwrap() {
                match event {
                    Feedback::Closed => {
                        self.closed.set(true);
                        return;
                    }
                    Feedback::Applied { request_id: ack } => assert_eq!(ack, request_id),
                    other => panic!("expected Applied, received {other:?}"),
                }
                break;
            }
            if !self.is_open() {
                return;
            }
            assert!(start.elapsed() < TIMEOUT, "update acknowledgment timeout");
            thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn camera_parameter_logging(&self, enabled: bool) {
        self.apply_request(|request_id| Request::CameraParameterLogging {
            request_id,
            enabled,
        });
    }

    /// Configure the live renderer without replacing scene or animation state.
    pub fn set_render_options(&self, options: RenderOptions) -> Result<(), String> {
        options.validate()?;
        self.apply_request(|request_id| Request::SetRenderOptions {
            request_id,
            options,
        });
        Ok(())
    }

    /// Show or hide a smoothed renderer repaint-rate overlay (not animation FPS).
    /// One diagnostic repaint shows zero after one second idle; it does not
    /// count as activity or renew the idle timer. No continuous repainting.
    pub fn show_fps(&self, enabled: bool) {
        self.apply_request(|request_id| Request::ShowFps {
            request_id,
            enabled,
        });
    }

    /// Show or hide live camera parameters in the viewport, independently of logging.
    pub fn show_camera_parameters(&self, enabled: bool) {
        self.apply_request(|request_id| Request::ShowCameraParameters {
            request_id,
            enabled,
        });
    }

    pub fn take_screenshot(&self) -> Result<ImageBuffer<Rgba<u8>, Vec<u8>>, ImageError> {
        if self.closed.get() {
            return Err(ImageError::Other("closed".to_string()));
        }
        while let Some(event) = self.transport.try_feedback().unwrap() {
            if event == Feedback::Closed {
                self.closed.set(true);
                return Err(ImageError::Closed);
            }
        }
        let request_id = self.request_id.get() + 1;
        self.request_id.set(request_id);
        self.transport
            .send_request(Request::<Scene>::TakeScreenshot { request_id })
            .unwrap();

        let start = Instant::now();
        loop {
            if let Some(event) = self.transport.try_feedback().unwrap() {
                match event {
                    Feedback::ScreenshotTaken {
                        request_id: ack,
                        width,
                        height,
                        rgba,
                    } => {
                        assert_eq!(ack, request_id);
                        let buffer: ImageBuffer<Rgba<u8>, _> =
                            ImageBuffer::from_raw(width, height, rgba)
                                .expect("Invalid dimensions or data");
                        return Ok(buffer);
                    }
                    Feedback::Closed => {
                        self.closed.set(true);
                        return Err(ImageError::Closed);
                    }
                    _ => {}
                }
            }
            if start.elapsed() > TIMEOUT {
                return Err(ImageError::Other("Screenshot feedback timeout".into()));
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Starts playback and returns once the renderer is initialized, not when it exits.
    /// Configure or update the returned viewer, then call `keep_alive` to wait.
    pub fn play(animation: Animation, width: f32, height: f32) -> Result<Self, RenderError> {
        if animation.frames.is_empty() {
            return Err(RenderError::NoFramesProvided);
        }

        Self::new()?.initialize_animation(animation, width, height)
    }

    /// Starts animation playback and returns immediately after initialization.
    /// The caller owns the child and can finalize it with `keep_alive`.
    pub fn play_with_executable(
        animation: Animation,
        width: f32,
        height: f32,
        executable: impl AsRef<std::path::Path>,
    ) -> Result<Self, RenderError> {
        if animation.frames.is_empty() {
            return Err(RenderError::NoFramesProvided);
        }
        Self::new_with_executable(executable)?.initialize_animation(animation, width, height)
    }

    fn initialize_animation(
        mut self,
        animation: Animation,
        width: f32,
        height: f32,
    ) -> Result<Self, RenderError> {
        self.transport
            .send_request(Request::<Scene>::InitializeAnimation {
                request_id: 1,
                animation,
                width,
                height,
            })
            .unwrap();
        assert_eq!(
            wait_event(&self.transport, self.child.get_mut()),
            Feedback::Initialized { request_id: 1 }
        );
        self.request_id.set(1);
        Ok(self)
    }

    pub fn save_video(
        animation: Animation,
        filename: &str,
        width: f32,
        height: f32,
        fps: Option<u32>, // If None, fps = 1 / animation.interval
    ) -> Result<Self, RenderError> {
        unimplemented!()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native_multisampling() -> u16 {
    std::env::var("COSMOL_VIEWER_MULTISAMPLING")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(4)
}

#[cfg(not(target_arch = "wasm32"))]
fn native_depth_buffer() -> u8 {
    std::env::var("COSMOL_VIEWER_DEPTH_BUFFER")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(24)
}

#[cfg(not(target_arch = "wasm32"))]
fn native_vsync() -> bool {
    std::env::var("COSMOL_VIEWER_VSYNC")
        .ok()
        .and_then(|value| match value.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        })
        .unwrap_or(true)
}

#[cfg(not(target_arch = "wasm32"))]
fn native_glow_options() -> eframe::egui_glow::GlowConfiguration {
    eframe::egui_glow::GlowConfiguration {
        vsync: native_vsync(),
        ..Default::default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn load_icon() -> IconData {
    let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/icon.png"));
    let image = image::load_from_memory(bytes)
        .expect("Failed to load icon")
        .into_rgba8();

    let (width, height) = image.dimensions();

    IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod keep_alive_tests {
    use super::*;
    use std::{io, sync::mpsc};

    // Run only in subprocesses created by these tests; no GUI or IPC is needed.
    #[test]
    fn child_process() {
        let Ok(mode) = std::env::var("COSMOL_VIEWER_KEEP_ALIVE_TEST_CHILD") else {
            return;
        };
        match mode.as_str() {
            "success" => std::process::exit(0),
            "failure" => std::process::exit(7),
            "wait" => {
                thread::sleep(Duration::from_secs(60));
                std::process::exit(0);
            }
            _ => panic!("unknown test child mode"),
        }
    }

    fn spawn_child(mode: &str) -> ChildGuard {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "keep_alive_tests::child_process"])
            .env("COSMOL_VIEWER_KEEP_ALIVE_TEST_CHILD", mode)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        ChildGuard(command.spawn().unwrap())
    }

    #[test]
    fn successful_child_exit_does_not_wait_for_input() {
        let mut child = spawn_child("success");
        let (_input_tx, input_rx) = mpsc::channel();
        wait_for_exit_or_input(&mut child.0, &input_rx).unwrap();
        assert!(child.0.try_wait().unwrap().unwrap().success());
    }

    #[test]
    fn unsuccessful_child_exit_returns_an_error() {
        let mut child = spawn_child("failure");
        let (_input_tx, input_rx) = mpsc::channel();
        let error = wait_for_exit_or_input(&mut child.0, &input_rx).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert_eq!(child.0.try_wait().unwrap().unwrap().code(), Some(7));
    }

    #[test]
    fn console_input_returns_while_child_is_still_running() {
        let mut child = spawn_child("wait");
        let (input_tx, input_rx) = mpsc::channel();
        input_tx.send(Ok(())).unwrap();
        wait_for_exit_or_input(&mut child.0, &input_rx).unwrap();
        assert!(child.0.try_wait().unwrap().is_none());
    }

    #[test]
    fn console_input_error_is_propagated() {
        let mut child = spawn_child("wait");
        let (input_tx, input_rx) = mpsc::channel();
        input_tx
            .send(Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "input error",
            )))
            .unwrap();
        let error = wait_for_exit_or_input(&mut child.0, &input_rx).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn idle_wait_can_be_interrupted() {
        let mut child = spawn_child("wait");
        let (_input_tx, input_rx) = mpsc::channel();
        let mut waits = 0;
        let error = wait_for_exit_or_input_with_wait(&mut child.0, &input_rx, |duration| {
            waits += 1;
            assert_eq!(duration, Duration::from_millis(20));
            Err::<(), _>(io::Error::new(io::ErrorKind::Interrupted, "interrupted"))
        })
        .unwrap_err();
        assert_eq!(waits, 1);
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert!(child.0.try_wait().unwrap().is_none());
    }

    #[test]
    fn disconnected_input_returns_an_error() {
        let mut child = spawn_child("wait");
        let (input_tx, input_rx) = mpsc::channel();
        drop(input_tx);
        let error = wait_for_exit_or_input(&mut child.0, &input_rx).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    }

    #[test]
    fn missing_renderer_executable_returns_a_spawn_error() {
        let missing = std::env::temp_dir().join(format!(
            "cosmol-missing-renderer-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        assert!(matches!(
            NativeGuiViewer::new_with_executable(missing),
            Err(RenderError::Spawn(error)) if error.kind() == io::ErrorKind::NotFound
        ));
    }

    #[test]
    fn self_launch_still_requires_registration() {
        assert!(matches!(
            NativeGuiViewer::new(),
            Err(RenderError::NotRegistered)
        ));
    }
}
