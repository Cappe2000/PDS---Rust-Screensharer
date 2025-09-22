use std::net::TcpListener;
use eframe::emath::{Pos2, Rect};
use egui::{Color32, ColorImage, IconData, TextureHandle, TextureOptions};
use image::{ImageReader};
use std::path::Path;
use std::process::Command;
use std::time::{Instant};
use egui::Context;
use local_ip_address::local_ip;
/*fn update_selection_area(ctx: &egui::Context, selected_area: &mut Option<Rect>) {

    // Get the pointer's position
    if let Some(pointer_pos) = ctx.input(|i| i.pointer.hover_pos()) {
        let scaled_x = pointer_pos.x ;
        let scaled_y = pointer_pos.y ;

        // Update the selected area's coordinates, applying the scaling factor
        if let Some(start_pos) = selected_area {
            *selected_area = Some(Rect::from_two_pos(
                Pos2::new(start_pos.min.x , start_pos.min.y ),
                Pos2::new(scaled_x, scaled_y),
            ));
        }
    }
}*/



#[derive(Clone, Debug)]
pub enum Shape {
    Rectangle(Rect, Color32),
    Arrow(Pos2, Pos2, Color32),

}

impl PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        match self {
            Shape::Rectangle(rect, color) => {
                match other {
                    Shape::Rectangle(rect2, color2) => {
                        if color2 == color && rect2 == rect{
                            return true;
                        }
                    }
                    Shape::Arrow(_, _, _) => {}
                }
            }
            Shape::Arrow(start_pos, end_pos, color) => {
                match other {
                    Shape::Rectangle(_,_) => {
                    }
                    Shape::Arrow(start, end, color2) => {
                        if start_pos == start && end_pos == end && color2 == color{
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Mode {
    Sender,
    Receiver,
    MonitorLost,
}

impl PartialEq for Mode {
    fn eq(&self, other: &Self) -> bool {
        if self == other {
            return true
        }
        false
    }
}

pub fn get_ip_and_port() -> Option<(String, u16)> {
    match local_ip() {
        Ok(ip) => {
            if let std::net::IpAddr::V4(ipv4) = ip {
                println!("L'indirizzo IPv4 del PC è: {}", ipv4);

                // Trova una porta libera
                match TcpListener::bind("0.0.0.0:0") {
                    Ok(listener) => {
                        let port = listener.local_addr().unwrap().port();
                        println!("Porta libera trovata: {}", port);
                        return Some((ipv4.to_string(), port));
                    }
                    Err(e) => eprintln!("Errore durante la ricerca di una porta libera: {}", e),
                }
            } else {
                println!("Non è stato trovato un indirizzo IPv4, ma un IPv6: {}", ip);
            }
        }
        Err(e) => eprintln!("Errore durante il recupero dell'indirizzo IP locale: {}", e),
    }
    None
}

pub fn load_icon(path: &Path) -> Result<IconData, Box<dyn std::error::Error>> {
    let image = ImageReader::open(path)?.decode()?.to_rgba8();
    let (width, height) = image.dimensions();
    let pixels = image.into_raw();

    Ok(IconData {
        rgba: pixels,
        width,
        height,
    })
}

pub fn shape_contains_point(shape: &Shape, point: Pos2) -> bool {
    match shape {
        Shape::Rectangle(rect,_) => rect.contains(point),
        Shape::Arrow(pos1,pos2,_) => {
            let rect = Rect::from_two_pos(*pos1, *pos2);
            rect.contains(point)
        }
    }
}

pub fn draw_shape(painter: &egui::Painter, shape: &Shape, is_selected: bool) {
    match shape {
        Shape::Rectangle(rect,color) => {
            painter.rect_filled(*rect, 0.0, *color);
            if is_selected {
                painter.rect_stroke(*rect, 0.0, egui::Stroke::new(2.0, Color32::YELLOW));
            }
        }
        Shape::Arrow(start,end,color) => {
            painter.arrow(*start, *end - *start, egui::Stroke::new(2.0, *color));
            if is_selected {
                let rect = Rect::from_two_pos(*start, *end);
                painter.rect_stroke(rect, 0.0, egui::Stroke::new(2.0, Color32::YELLOW));
            }
        }
    }
}

pub fn is_ffmpeg_installed() -> bool {
    match Command::new("ffmpeg").arg("-version").output() {
        Ok(output) => {
            println!("{}", String::from_utf8_lossy(&output.stdout));
            output.status.success()
        },
        Err(err) => {
            println!("Erroe nell installazione di FFMPEG: {:?}", err);
            false
        },
    }
}

pub fn install_ffmpeg() -> Result<bool, Box<dyn std::error::Error>> {
    if cfg!(target_os = "windows") {
        println!("Tentativo di installare FFmpeg su Windows...");
        match Command::new("cmd")
            .args(&["/C", "choco install ffmpeg -y"])
            .status()
        {
            Ok(status) if status.success() => Ok(true),
            _ =>{
                let err = "Impossibile Installare FFMPEG su Windows.".parse::<u32>().unwrap_err();
                Err(Box::new(err))
            },
        }
    } else if cfg!(target_os = "macos") {
        println!("Tentativo di installare FFmpeg su macOS...");
        match Command::new("brew")
            .args(&["install", "ffmpeg"])
            .status()
        {
            Ok(status) if status.success() => Ok(true),
            _ => {
                let err = "Impossibile Installare FFMPEG su macOS.".parse::<u32>().unwrap_err();
                Err(Box::new(err))
            },
        }
    } else if cfg!(target_os = "linux") {
        println!("Tentativo di installare FFmpeg su Linux...");
        match Command::new("sudo")
            .args(&["apt", "install", "-y", "ffmpeg"])
            .status()
        {
            Ok(status) if status.success() => Ok(true),
            _ => {
                let err = "Impossibile Installare FFMPEG su Linux.".parse::<u32>().unwrap_err();
                Err(Box::new(err))
            },
        }
    } else {
        let err = "Sistema operativo non supportato per l'installazione automatica di FFmpeg.".parse::<u32>().unwrap_err();
        Err(Box::new(err))
    }
}
#[cfg(target_os = "windows")]
pub fn check_gpu() -> bool{
    let timer = Instant::now();
    let output = Command::new("wmic")
        .arg("path")
        .arg("win32_videocontroller")
        .arg("get")
        .output()
        .expect("Failed to execute command");

    let output_str = String::from_utf8_lossy(&output.stdout);

    if output_str.contains("Video"){
        let duration = timer.elapsed();
        println!("4. Check GPU lasted: {:?}", duration);
        true
    } else {
        false
    }
}
#[cfg(target_os = "linux")]
pub fn check_gpu() -> bool{
    let output = Command::new("lspci")
        .arg("-mm")
        .output()
        .expect("Failed to execute command");

    let output_str = String::from_utf8_lossy(&output.stdout);

    if output_str.to_lowercase().contains("vga") || output_str.to_lowercase().contains("3d"){
        true
    } else {
        false
    }
}
#[cfg(target_os = "macos")]
pub fn check_gpu() -> bool{
    let timer = Instant::now();
    let output = Command::new("system_profiler")
        .arg("SPDisplaysDataType")
        .output()
        .expect("Failed to execute system_profiler");

    // Controlla se ci sono informazioni sulla scheda grafica
    let output_str = String::from_utf8_lossy(&output.stdout);

    if output_str.contains("Graphics/Displays") {
        let duration = timer.elapsed();
        println!("4. Check GPU lasted: {:?}", duration);
        true
    } else {
        let duration = timer.elapsed();
        println!("4. Check GPU lasted: {:?}", duration);
        false
    }
}


pub fn vec_u8_to_texture(
    ctx: &Context,
    image_data: Vec<u8>, // Dati immagine in formato RGBA
    width: usize,
    height: usize,
) -> Result<TextureHandle, String> {
    // Creazione di ColorImage da dati grezzi
    if width*height*4 != image_data.len() {
        return Err("Size out of bounds".into());
    }
    let color_image = ColorImage::from_rgba_unmultiplied([width, height], &image_data);
    // Creazione della texture
    Ok(ctx.load_texture("my_texture", color_image, TextureOptions::default()))
}

pub fn bgr_to_rgb(bgra: &[u8]) -> Vec<u8> {
    assert_eq!(bgra.len() % 4, 0, "Data length must be a multiple of 4");
    let mut rgba = vec![0u8; bgra.len()];

    for (chunk, rgba_chunk) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
        rgba_chunk[0] = chunk[2]; // R
        rgba_chunk[1] = chunk[1]; // G
        rgba_chunk[2] = chunk[0]; // B
        rgba_chunk[3] = chunk[3]; // A
    }

    rgba
}