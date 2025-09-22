use crate::app_state::app_state::AppState;
use crate::general::check_gpu;
use chrono::Local;
use chrono::{DateTime, Utc};
use eframe::epaint::textures::TextureOptions;
use eframe::epaint::{ColorImage, TextureHandle};
use image::{ImageBuffer, Rgba};
use once_cell::sync::Lazy;
// Import SockAddr
use std::collections::HashMap;
use std::convert::TryInto;
use std::error::Error;
use std::io::Write;
#[cfg(target_family = "unix")]
use std::os::unix::io::{FromRawFd, IntoRawFd};
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
/*
use std::{
    error::Error,
    net::{IpAddr, Ipv4Addr},
};
use tokio::net::UdpSocket;
use crate::general::check_gpu;
use tokio::net::TcpListener;
use tokio::io::AsyncReadExt;
*/
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::task;
use tokio::time::sleep;
use crate::send::MAX_PACKET_SIZE;

pub static END_RECEIVE_STATE: Lazy<Arc<AtomicBool>> = Lazy::new(|| Arc::new(AtomicBool::new(false)));
struct FrameBuffer {
    chunks: Vec<Option<Vec<u8>>>, // Buffer for chunks
    received_chunks: u32,         // Number of received chunks
    total_chunks: u32,            // Total number of chunks expected
}
const MAX_CONNECTIONS_RETRY: usize = 5;
pub async fn multicast_receiver(
    address: &str,
    port: u16,
    state: Arc<Mutex<AppState>>,
    ctx_clone: Arc<egui::Context>) -> Result<(), Box<dyn Error>>
{
    END_RECEIVE_STATE.store(false,Ordering::Relaxed);
    let gpu_available = check_gpu();
    let sender_address = format!("{address}:{port}");
    let mut socket: Option<TcpStream> = None;
    let mut retries = 0;
    while retries < MAX_CONNECTIONS_RETRY {
        match TcpStream::connect(sender_address.clone()).await {
            Ok(s) => {
                println!("0.1 Successful connection to {}", s.peer_addr().unwrap());
                if let Ok(mut state_clone) = state.lock() {
                    state_clone.connection = true;
                }
                socket = Some(s);
                break;
                // Usa il socket per la comunicazione
            }
            Err(e) => {
                eprintln!(
                    "0.1 Error during connection to {}: {}.\n
                    Retry {} of {MAX_CONNECTIONS_RETRY}...",
                    sender_address, e, retries+1
                );
                retries += 1;
                sleep(Duration::from_secs(2)).await;
            }
        }
        if END_RECEIVE_STATE.load(Ordering::Relaxed) {
            println!("0.2 Receiving closed");
            return Ok(());
        }
    }

    // Ora puoi usare il socket se è stato assegnato
    if socket.is_none(){
        eprintln!("1.1 Socket non disponibile, connessione fallita.");
        if let Ok(mut state_clone) = state.lock() {
            state_clone.is_receiver_view = true;
            state_clone.mode = None;
        }
        return Ok(());
    }

    let mut socket = socket.unwrap();

    let mut frame_buffers: HashMap<u32, FrameBuffer> = HashMap::new();
    let mut last_frame_id = 0;
    let empty_received = Arc::new(AtomicBool::new(false));

    let mut buf = vec![0u8; MAX_PACKET_SIZE];
    loop {
        if END_RECEIVE_STATE.load(Ordering::Relaxed) {
            break;
        }
        let packet_size = match socket.read(&mut buf).await {
            Ok(0) => {
                println!("2.1 Client disconnected");
                None
            }
            Ok(n) => {
                println!("2.1 Received packet of size {}", n);
                if n <= 16 {
                    println!("2.1 Packet too small: {}", n);
                    continue;
                }
                // Elabora il pacchetto
                Some(n)
            }
            Err(e) => {
                eprintln!("2.1 Error reading from socket {:?}: {}", socket.peer_addr(), e);
                None
            }
        };
        if packet_size.is_none() {
            break;
        }
        let packet_size = packet_size.unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
        let mut offset = 0;

        // Get Frame ID (u32)
        let frame_id = u32::from_be_bytes(buf[offset..offset + 4].try_into().unwrap());
        if frame_id > last_frame_id+1000 {
            eprintln!("2.2 Packet is wrong: frame number is too large: {frame_id} - discard it");
            continue;
        }
        offset += 4;
        // Get Frame Width (u32)
        let width = u32::from_be_bytes(buf[offset..offset + 4].try_into().unwrap());
        if width > 5000 {
            eprintln!("2.2 Packet is wrong: width: {width} - discard it");
            continue;
        }
        offset += 4;
        // Get Frame Height (u32)
        let height = u32::from_be_bytes(buf[offset..offset + 4].try_into().unwrap());
        if height > 5000 {
            eprintln!("2.2 Packet is wrong: height: {height} - discard it");
            continue;
        }
        offset += 4;

        // Get Frame Total Chunk (u32)
        let total_chunks = u32::from_be_bytes(buf[offset..offset + 4].try_into().unwrap());
        if total_chunks > 5000 {
            eprintln!("2.2 Packet is wrong: chunk number {total_chunks} - discard it");
            continue;
        }
        offset += 4;



        // Get Frame Chunk Index (u32)
        let chunk_index = u32::from_be_bytes(buf[offset..offset + 4].try_into().unwrap());
        if chunk_index > 5000 {
            eprintln!("2.2 Packet is wrong: chunk index {chunk_index} - discard it");
            continue;
        }
        offset += 4;

        let datetime = DateTime::<Utc>::from(SystemTime::UNIX_EPOCH + Duration::from_millis(now as u64));
        println!("2.2 Received Chunk {}/{total_chunks} \n
        of frame {frame_id} of:\n
        size {width} x {height} \n
        dimension {packet_size} \n
        received at: {datetime}\n
        last frame was {last_frame_id}", chunk_index +1);


        if total_chunks == 0 && chunk_index == 0 {
            println!("2.3 Cast Ended");
            empty_received.store(true, Ordering::Relaxed);
            if let Ok(mut state_clone) = state.lock() {
                state_clone.received_frames.clear();
                state_clone.end_send = true;
            }
            last_frame_id = 0;
            //ctx_clone.request_repaint();
            frame_buffers.clear();
            break;
        }
        if width == 0 && height == 0 {
            println!("2.3 Cast Paused");
            empty_received.store(true, Ordering::Relaxed);
            if let Ok(mut state_clone) = state.lock() {
                state_clone.received_frames.clear();
                state_clone.pause_receiver = true;
            }
            ctx_clone.request_repaint();
            frame_buffers.clear();
            continue;
        }
        if empty_received.load(Ordering::Relaxed) {
            println!("2.3 Cast Resumed");
            if let Ok(mut state_clone) = state.lock() {
                state_clone.end_send = false;
                state_clone.pause_receiver = false;
            }
            empty_received.store(false, Ordering::Relaxed);
        }
          
        let chunk_data = &buf[offset..packet_size];
        let buffer = frame_buffers.entry(frame_id).or_insert_with(|| FrameBuffer {
            chunks: vec![None; total_chunks as usize],
            received_chunks: 0,
            total_chunks,
        });

        if buffer.chunks[chunk_index as usize].is_none() {
            buffer.chunks[chunk_index as usize] = Some(chunk_data.to_vec());
            buffer.received_chunks += 1;
        } else {
            eprintln!("2.4 Duplicate chunk: frame_id={}, chunk_index={}", frame_id, chunk_index);
        }

        if buffer.received_chunks == buffer.total_chunks {
            println!("2.5 Received all chunks of frame {frame_id}");
            if last_frame_id > frame_id {
                frame_buffers.remove(&frame_id);
                continue;
            }
            last_frame_id = frame_id;
            let full_frame = buffer
                .chunks
                .iter()
                .flat_map(|chunk| chunk.as_ref().unwrap())
                .cloned()
                .collect::<Vec<u8>>();

            frame_buffers.remove(&frame_id);
            let mut frame_to_remove = Vec::new();
            if frame_buffers.len() > 50 {
                for (frame_id, _) in frame_buffers.iter() {
                    if *frame_id < last_frame_id {
                        frame_to_remove.push(*frame_id);
                    }
                }
            }
            for frame_id in frame_to_remove {
                frame_buffers.remove(&frame_id);
            }
            let state_clone = Arc::clone(&state);
            let ctx_clone = Arc::clone(&ctx_clone);
            let empty_received_clone = Arc::clone(&empty_received);

            task::spawn(async move {
                process_frame(
                    frame_id,
                    full_frame,
                    state_clone,
                    ctx_clone,
                    gpu_available,
                    empty_received_clone,
                    width,
                    height
                ).await;
            });
        }
    }
    frame_buffers.clear();
    buf.clear();
    drop(frame_buffers);
    drop(buf);
    println!("6.1 Receiver stopped");
    println!("6.2 Socket closed {:?}", socket.shutdown().await);
    if let Ok(mut state_clone) = state.lock() {
        state_clone.received_frames.clear();
    }
    Ok(())
}

async fn process_frame(
    frame_id: u32,
    full_frame: Vec<u8>,
    state: Arc<Mutex<AppState>>,
    ctx_clone: Arc<egui::Context>,
    gpu_available:bool,
    empty: Arc<AtomicBool>,
    width:u32,
    height: u32)
{
    if END_RECEIVE_STATE.load(Ordering::Relaxed) {
        println!("3.1 Terminating process frame");
        return;
    }
    if empty.load(Ordering::Relaxed) {
        println!("3.1 No Frame Received");
        return;
    }
    let empty_clone = empty.clone();
    let decoded_result = task::spawn_blocking(
        move || decode_with_ffmpeg(&full_frame, empty_clone.load(Ordering::Relaxed), gpu_available, width, height)
    ).await;
    if END_RECEIVE_STATE.load(Ordering::Relaxed) {
        println!("3.1 Terminating process frame");
        return;
    }
    if empty.load(Ordering::Relaxed) {
        println!("3.1 No Frame Received");
        return;
    }
    if let Ok(Ok(color_image)) = decoded_result {
        if color_image.is_empty() {
            return;
        }
        let image = ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &color_image);
        // Creazione della texture
        let texture_handle = ctx_clone.load_texture("my_texture", image, TextureOptions::default());

        if let Ok(mut state_lock) = state.lock() {
            // Limit stored frames to avoid memory bloat
            if state_lock.received_frames.len() > 10 {
                let _ = state_lock.received_frames.remove(0);
            }
            if empty.load(Ordering::Relaxed) {
                println!("3.1 No Frame Received");
                return;
            }
            if state_lock.end_send {
                println!("3.1 Receive Terminate");
                return;
            }
            state_lock.received_frames.push(texture_handle);

            // Send frame to FFmpeg if recording
            if state_lock.is_recording {
                if let Some(ref mut process) = state_lock.recording_process {
                    if let Some(stdin) = process.stdin.as_mut() {
                        let raw_frame = color_image; // Raw RGBA frame
                        if let Err(e) = stdin.write_all(&*raw_frame) {
                            eprintln!("Failed to write frame to FFmpeg: {}", e);
                            state_lock.is_recording = false; // Stop recording on failure
                        }
                    }
                }
            }

            // Start FFmpeg process if recording is requested
            if state_lock.is_recording && state_lock.recording_process.is_none() {
                if let Some(first_frame) = state_lock.received_frames.get(0) {
                    let (width, height) = (first_frame.size()[0] as u32, first_frame.size()[1] as u32);
                    let fps = 3; // Set frame rate
                    let output_file = Local::now().format("rec_%d-%m-%Y_%H-%M-%S.mp4").to_string();
                    match start_ffmpeg_process(width, height, fps, output_file.as_str(), gpu_available) {
                        Ok(process) => state_lock.recording_process = Some(process),
                        Err(e) => {
                            eprintln!("Failed to start FFmpeg process: {}", e);
                            state_lock.is_recording = false;
                        }
                    }
                }
            }

            // Stop FFmpeg process if recording has ended
            if !state_lock.is_recording {
                if let Some(mut process) = state_lock.recording_process.take() {
                    if let Some(stdin) = process.stdin.take() {
                        drop(stdin); // Close stdin to signal FFmpeg to finish
                    }

                    if let Err(e) = process.wait() {
                        eprintln!("Failed to wait for FFmpeg process: {}", e);
                    }
                }
            }

            state_lock.new_frame_received.store(true, Ordering::SeqCst);
        }
    }
    else {
        eprintln!("3.1 Failed to decode frame {}", frame_id);
        return;
    }
}
fn decode_with_ffmpeg(frame_data: &[u8], empty: bool, gpu_available:bool, width:u32, height:u32) -> Result<Vec<u8>, Box<dyn Error + Send + Sync>> {
    if empty {
        return Err(format!("4.1 FFmpeg process finished with empty image").into());
    }
    let mut child = get_child(gpu_available, width, height);
    let now = Instant::now();
    // Write H.265 frame data to stdin in a separate scope
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(frame_data)?;
        // Explicitly drop stdin to signal EOF to FFmpeg
        drop(stdin);
    }
    println!("4.1 Stdin took {:?}", now.elapsed());
    // Read the decoded frame from stdout
    let output = child.wait_with_output()?;
    if !output.status.success() {
        eprintln!("4.2 FFmpeg process finished with empty image");
        return Err(format!("4.2 FFmpeg process failed with status: {}", output.status).into());
    }

    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(width, height, output.stdout)
        .ok_or_else(|| "4.3 Failed to create image buffer")?;
    let duration = now.elapsed();
    println!("4.5 Image decoded in {:?}", duration);
    if END_RECEIVE_STATE.load(Ordering::Relaxed) {
        return Ok(Vec::new());
    }
    Ok(img.to_vec())
}

#[cfg(target_os = "windows")]
fn get_child(gpu_available: bool, width:u32, height:u32) -> Child {
    let now = Instant::now();
    let result = if gpu_available {
        Command::new("ffmpeg")
            .arg("-f").arg("hevc")  // Specify input format explicitly
            .arg("-i").arg("pipe:0")
            .arg("-pix_fmt").arg("bgra")
            .arg("-f").arg("rawvideo")
            .arg("-pix_fmt").arg("rgba")
            .arg("-vf").arg(format!("scale={}x{}", width, height))
            .arg("pipe:1")
            .arg("-hwaccel").arg("cuda")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn().expect("Failed to spawn child process")
    }
    else {
        Command::new("ffmpeg")
            .arg("-f").arg("hevc")  // Specify input format explicitly
            .arg("-i").arg("pipe:0")
            .arg("-pix_fmt").arg("bgra")
            .arg("-f").arg("rawvideo")
            .arg("-pix_fmt").arg("rgba")
            .arg("-vf").arg(format!("scale={}x{}", width, height))
            .arg("pipe:1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn().expect("Failed to spawn child process")
    };

    let duration = now.elapsed();
    println!("5.1 the get_child function took: {:?}", duration);
    result
}
#[cfg(target_os = "windows")]
fn start_ffmpeg_process(width: u32, height: u32, fps: u32, output_file: &str,gpu_available:bool) -> Result<Child, Box<dyn Error>> {
    if gpu_available{
        let ffmpeg = Command::new("ffmpeg")
            .arg("-y") // Overwrite output file if it exists
            .arg("-f").arg("rawvideo") // Raw video format
            .arg("-pixel_format").arg("rgba") // RGBA pixel format
            .arg("-video_size").arg(format!("{}x{}", width, height)) // Frame dimensions
            .arg("-framerate").arg(fps.to_string()) // Frame rate
            .arg("-i").arg("pipe:0") // Read input from stdin
            .arg("-c:v").arg("h264_nvenc")
            .arg("-hwaccel")
            .arg("cuvid")// Encode to H.264
            .arg("-pix_fmt").arg("yuv420p") // Output format
            .arg(output_file) // Output file
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(ffmpeg)
    }
    else {
        let ffmpeg = Command::new("ffmpeg")
            .arg("-y") // Overwrite output file if it exists
            .arg("-f").arg("rawvideo") // Raw video format
            .arg("-pixel_format").arg("rgba") // RGBA pixel format
            .arg("-video_size").arg(format!("{}x{}", width, height)) // Frame dimensions
            .arg("-framerate").arg(fps.to_string()) // Frame rate
            .arg("-i").arg("pipe:0") // Read input from stdin
            .arg("-c:v").arg("libx264") // Encode to H.264
            .arg("-pix_fmt").arg("yuv420p") // Output format
            .arg(output_file) // Output file
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(ffmpeg)
    }
}

#[cfg(target_os = "linux")]
fn get_child(_:bool, width:u32, height:u32) -> Child {
    Command::new("ffmpeg")
        .arg("-f").arg("hevc")  // Specify input format explicitly
        .arg("-i").arg("pipe:0")
        .arg("-pix_fmt").arg("bgra")
        .arg("-f").arg("rawvideo")
        .arg("-pix_fmt").arg("rgba")
        .arg("-vf").arg(format!("scale={}x{}", width, height))
        .arg("pipe:1")
        .arg("-hwaccel")
        .arg("vaapi")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())  // Capture stderr for debugging
        .spawn().expect("Failed to spawn child process")
}
#[cfg(target_os = "linux")]
fn start_ffmpeg_process(width: u32, height: u32, fps: u32, output_file: &str, gpu_available:bool) -> Result<Child, Box<dyn Error>> {
    let ffmpeg = Command::new("ffmpeg")
        .arg("-y") // Overwrite output file if it exists
        .arg("-f").arg("rawvideo") // Raw video format
        .arg("-pixel_format").arg("rgba") // RGBA pixel format
        .arg("-video_size").arg(format!("{}x{}", width, height)) // Frame dimensions
        .arg("-framerate").arg(fps.to_string()) // Frame rate
        .arg("-i").arg("pipe:0") // Read input from stdin
        .arg("-c:v").arg("h264_vaapi")
        .arg("-pix_fmt").arg("yuv420p") // Output format
        .arg(output_file) // Output file
        .stdin(Stdio::piped())
        .spawn()?;
    Ok(ffmpeg)

}

#[cfg(target_os = "macos")]
fn get_child(gpu_available:bool, width:u32, height:u32) -> Child {
    if gpu_available{
        Command::new("ffmpeg")
            .arg("-f").arg("hevc")  // Specify input format explicitly
            .arg("-i").arg("pipe:0")
            .arg("-pix_fmt").arg("bgra")
            .arg("-f").arg("rawvideo")
            .arg("-pix_fmt").arg("rgba")
            .arg("-vf").arg(format!("scale={}x{}", width, height))
            .arg("pipe:1")
            .arg("-hwaccel")
            .arg("videotoolbox")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())  // Capture stderr for debugging
            .spawn().expect("Failed to spawn child process")
    } else {
        println!("Nessuna scheda grafica trovata.");
        Command::new("ffmpeg")
            .arg("-f").arg("hevc")  // Specify input format explicitly
            .arg("-i").arg("pipe:0")
            .arg("-pix_fmt").arg("bgra")
            .arg("-f").arg("rawvideo")
            .arg("-pix_fmt").arg("rgba")
            .arg("-vf").arg(format!("scale={}x{}", width, height))
            .arg("pipe:1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())  // Capture stderr for debugging
            .spawn().expect("Failed to spawn child process")
    }

}
#[cfg(target_os = "macos")]
fn start_ffmpeg_process(width: u32, height: u32, fps: u32, output_file: &str, gpu_available:bool) -> Result<Child, Box<dyn Error>> {
    if gpu_available{
        let ffmpeg = Command::new("ffmpeg")
            .arg("-y") // Overwrite output file if it exists
            .arg("-f").arg("rawvideo") // Raw video format
            .arg("-pixel_format").arg("rgba") // RGBA pixel format
            .arg("-video_size").arg(format!("{}x{}", width, height)) // Frame dimensions
            .arg("-framerate").arg(fps.to_string()) // Frame rate
            .arg("-i").arg("pipe:0") // Read input from stdin
            .arg("-c:v").arg("h264_videotoolbox")// Encode to H.264
            .arg("-pix_fmt").arg("yuv420p") // Output format
            .arg(output_file) // Output file
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(ffmpeg)
    }else {
        println!("Nessuna scheda grafica trovata.");
        let ffmpeg = Command::new("ffmpeg")
            .arg("-y") // Overwrite output file if it exists
            .arg("-f").arg("rawvideo") // Raw video format
            .arg("-pixel_format").arg("rgba") // RGBA pixel format
            .arg("-video_size").arg(format!("{}x{}", width, height)) // Frame dimensions
            .arg("-framerate").arg(fps.to_string()) // Frame rate
            .arg("-i").arg("pipe:0") // Read input from stdin
            .arg("-c:v").arg("libx264") // Encode to H.264
            .arg("-pix_fmt").arg("yuv420p") // Output format
            .arg(output_file) // Output file
            .stdin(Stdio::piped())
            .spawn()?;
        Ok(ffmpeg)
    }

}

fn create_texture_handle_from_color_image(ctx: &egui::Context, color_image: &ColorImage) -> TextureHandle {
    ctx.load_texture("frame_texture", color_image.clone(), TextureOptions::default())
}