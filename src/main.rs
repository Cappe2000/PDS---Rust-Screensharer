mod my_app;
mod app_state;
use app_state::app_state::AppState;
mod general;
mod send;
mod receive;

use crate::general::{ load_icon};
use crate::my_app::my_app::MyApp;
use eframe::egui;
use std::path::{Path};
use std::sync::{Arc, Mutex};

#[tokio::main]
async fn main() {

    let icon_path = Path::new("resources/Icon.png");
    //let icon_path = get_resource_path("Icon.png");
    let icon_data = load_icon(icon_path).expect("Impossible to load the icon");

    let title = String::from("Screen Cast");
    let native_options = eframe::NativeOptions {
        centered: true,
        viewport: egui::ViewportBuilder {
            title: Some(title.clone()),
            icon: Some(Arc::from(icon_data)),
            // Use default OS decorations
            decorations: Some(true),
            transparent: Some(true), // Disable transparency for proper window handling
            resizable: Some(true),    // Allow resizing
            maximize_button: Some(true), // Enable maximize button
            maximized: Some(false),
            ..Default::default()
        },
        ..Default::default()
    };

    let app_state = Arc::new(Mutex::new(AppState::default()));
    let _ = eframe::run_native(
        "Screen Cast",
        native_options,
        Box::new(|cc| Ok(Box::new(MyApp::new(
            app_state,
            None,
            10.0,
            cc,
            title,
        )))),
    );
    return;
}
