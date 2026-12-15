#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use lineleaf::app::App;
use lineleaf::settings::Store;

fn main() -> std::process::ExitCode {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    match run(paths) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("LineLeaf could not start: {error}");
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("LineLeaf could not start")
                .set_description(format!(
                    "{error}\n\nLineLeaf needs a graphics driver with Vulkan, Metal, DirectX 12 \
                     or OpenGL ES 3."
                ))
                .show();
            std::process::ExitCode::FAILURE
        }
    }
}

fn run(paths: Vec<PathBuf>) -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the bundled icon is a valid PNG");
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("LineLeaf")
            .with_app_id("lineleaf")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([820.0, 520.0])
            .with_icon(icon),
        renderer: eframe::Renderer::Wgpu,
        centered: true,
        ..Default::default()
    };
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.power_preference = wgpu::PowerPreference::LowPower;
    setup.device_descriptor = Arc::new(|adapter| wgpu::DeviceDescriptor {
        label: Some("LineLeaf"),
        required_limits: wgpu::Limits {
            max_texture_dimension_2d: 8192,
            ..wgpu::Limits::downlevel_webgl2_defaults()
        }
        .using_resolution(adapter.limits()),
        ..Default::default()
    });
    options.wgpu_options.wgpu_setup = setup.into();
    eframe::run_native(
        "LineLeaf",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, paths, Store::default_location())?))),
    )
}
