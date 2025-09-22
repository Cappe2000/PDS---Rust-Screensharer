use crate::app_state::app_state::SendState;
use crate::general::check_gpu;
#[cfg(target_os = "macos")]
use core_graphics::display::{CGDirectDisplayID, CGDisplay, CGGetActiveDisplayList};
use eframe::emath::Rect;
use image::{imageops, Rgba, RgbaImage};
use once_cell::sync::Lazy;
#[cfg(any(target_os = "windows", target_os="linux"))]
use scrap::{Capturer, Display};
use socket2::{Domain, Socket, Type};
use std::io::{ Write};
use std::net::SocketAddr;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::{error::Error, thread};
use std::time::{SystemTime, UNIX_EPOCH};
use chrono::{DateTime, Utc};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::sync::{Notify, RwLock};
use tokio::time::{timeout, Duration, Instant};

// Add this to bring the Write trait into scope
pub static SEND_STATE: Lazy<Arc<Mutex<SendState>>> = Lazy::new(|| Arc::new(Mutex::new(SendState::default())));
pub static PAUSE_STATE: Lazy<Arc<(Mutex<bool>, Condvar)>> = Lazy::new(|| {
    Arc::new((Mutex::new(false), Condvar::new()))
});
pub static END_SEND_STATE: Lazy<Arc<AtomicBool>> = Lazy::new(|| Arc::new(AtomicBool::new(false)));
pub static MONITOR_LOST: Lazy<Arc<AtomicBool>> = Lazy::new(|| Arc::new(AtomicBool::new(false)));
static GPU_AVAIBLE: Lazy<Arc<AtomicBool>> = Lazy::new(|| Arc::new(AtomicBool::new(false)));
pub static MONITOR_CHANGE: Lazy<Arc<(AtomicBool,AtomicUsize)>> = Lazy::new(|| Arc::new((AtomicBool::new(false),AtomicUsize::new(0))));
pub const MAX_PACKET_SIZE: usize = 1460; // Adjust according to your needs
// Adjust according to your needs

pub async fn multicast_caster(
    address: &str,
    port: u16,
    display_num: usize,
    scale_factor: f32) -> Result<(), Box<dyn Error>>
{
    END_SEND_STATE.store(false, Ordering::SeqCst);
    let socket_addr: SocketAddr = format!("{address}:{port}").parse()?;
    let socket = Socket::new(Domain::IPV4, Type::STREAM, None)?;
    socket.set_reuse_address(true)?;
    let mut buffer_size = 1_048_576; // Inizia con 1 MB
    loop {
        if socket.set_send_buffer_size(buffer_size).is_ok() {
            println!("Buffer size set to {}", buffer_size);
            buffer_size *= 2; // Raddoppia il buffer per testare il limite
            if buffer_size > 1_048_576 * 8 {
                buffer_size = 1_048_576 * 8;
                break;
            }
        } else {
            println!("Failed at buffer size {}", buffer_size);
            break;
        }
    }
    //socket.set_read_timeout(Some(Duration::from_secs(1)))?;
    //socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    socket.bind(&socket_addr.into())?;
    socket.listen(128)?;
    socket.set_nonblocking(true)?; // Rendi il socket non bloccante.
    let listener = TcpListener::from_std(socket.into())?;

    println!("Listening on {}", listener.local_addr()?);

    GPU_AVAIBLE.store(check_gpu(), Ordering::Relaxed);

    let clients = Arc::new(RwLock::new(Vec::new()));
    let num_clients = Arc::new(AtomicUsize::new(0));
    let num_clients_clone = Arc::clone(&num_clients);

    let frame_id = Arc::new(AtomicU32::new(0));

    // Set up a channel for sending frames to the encoding pool
    let (encode_tx, encode_rx) = std::sync::mpsc::sync_channel(10); // Only buffer the latest frame

    let notify_end = Arc::new(Notify::new());
    let notify_pause = Arc::new(AtomicBool::new(false));
    //let notify_end_clone = Arc::clone(&notify_end);
    let notify_pause_clone = Arc::clone(&notify_pause);
    let pause = Arc::clone(&PAUSE_STATE);
    let frame_id_clone = Arc::clone(&frame_id);
    let clients_clone = Arc::clone(&clients);
    let shutdown_notify_clone = Arc::clone(&notify_end);

    tokio::spawn(async move {
        loop {
            tokio::select! {
                // Timeout di 1 secondo per verificare shutdown e accettare connessioni
                conn = timeout(Duration::from_secs(1), listener.accept()) => {
                    match conn {
                        Ok(Ok((stream, addr))) => {
                            println!("0.1 New client connected: {}", addr);
                            clients_clone.write().await.push(stream);
                            num_clients_clone.fetch_add(1, Ordering::Relaxed);
                            println!("0.2 num clients = {}", num_clients_clone.load(Ordering::Relaxed));
                        }
                        Ok(Err(e)) => {
                            eprintln!("0.1 Failed to accept connection: {}", e);
                        }
                        Err(_) => {
                            // Timeout scaduto, verifica il segnale di shutdown
                            println!("0.1 Timeout scaduto, nessuna connessione ricevuta. Riprendo l'ascolto...");
                            if END_SEND_STATE.load(Ordering::Relaxed) {
                                println!("0.3 Shutdown signal received.");
                                break;
                            }
                            continue;
                        }
                    }
                }
            }
        }
        println!("0.4 Cleaning up resources...");
        drop(clients_clone);
        drop(listener);
    });

    let clients_clone = Arc::clone(&clients);
    let num_clients_clone = Arc::clone(&num_clients);
    // Thread for capturing frames
    thread::spawn(move || {
        let mut capturer = get_capturer(display_num);
        let mut duration = Duration::from_millis(0);
        let mut i = 0;
        let mut timer_start = Instant::now();
        while !END_SEND_STATE.load(Ordering::Relaxed) {
            let duration_wait = timer_start.elapsed();
            println!("1.1 Capture thread waited {:?}", duration_wait);
            timer_start = Instant::now();
            let (lock, cvar) = &*pause;
            let mut ready = lock.lock().unwrap();
            // Check if transmission is paused
            while *ready {
                println!("1.2 Capture Thread: Pause Mode");
                notify_pause_clone.store(true, Ordering::Relaxed);
                let mut packet = Vec::new();
                let total_chunks: u32 = 0;
                let chunk_index:u32 = 1;
                let frame_id = frame_id_clone.load(Ordering::SeqCst);
                packet.extend_from_slice(&frame_id.to_be_bytes()); // Frame ID
                packet.extend_from_slice(&0u32.to_be_bytes());
                packet.extend_from_slice(&0u32.to_be_bytes());
                packet.extend_from_slice(&total_chunks.to_be_bytes()); // Total chunks
                packet.extend_from_slice(&chunk_index.to_be_bytes()); // Sequence number
                let clients_guard = clients_clone.try_read().unwrap();
                let mut client_to_remove = Vec::new();
                for (i, client) in clients_guard.iter().enumerate() {
                    match client.try_write(&packet) {
                        Ok(_) => {
                            println!("1.3 Send Pause From {:?} to {:?}", client.local_addr(), client.peer_addr());
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::BrokenPipe => {
                            eprintln!("1.3 Send Pause: Broken pipe error for client {:?}: {:?}", client.peer_addr(), e);
                            client_to_remove.push(i);
                        }
                        Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            eprintln!("1.3 Send Pause: Would block error for client {:?}: {:?}", client.peer_addr(), e);
                        }
                        Err(e) => {
                            eprintln!("1.3 Send Pause: Unexpected error for client {:?}: {:?}", client.peer_addr(), e);
                            client_to_remove.push(i);
                        }
                    }
                }

                drop(clients_guard);
                if !client_to_remove.is_empty() {
                    let mut clients_guard = clients_clone.try_write().unwrap();
                    for i in client_to_remove{
                        println!("1.4 Removed client: {:?}", clients_guard.swap_remove(i).peer_addr());
                        num_clients_clone.fetch_sub(1, Ordering::Relaxed);
                        println!("1.4 num clients = {}", num_clients_clone.load(Ordering::Relaxed));
                    }
                }
                let mut send_state = SEND_STATE.lock().unwrap();
                send_state.frame = None;
                drop(send_state);
                ready = cvar.wait(ready).unwrap();
            }
            drop(ready);
            notify_pause_clone.store(false, Ordering::Relaxed);
            let monitor_change = &*MONITOR_CHANGE;
            if monitor_change.0.load(Ordering::Relaxed) {
                monitor_change.0.store(false, Ordering::Relaxed);
                capturer = get_capturer(monitor_change.1.load(Ordering::Relaxed));
            }

            let res = capture_frame(&mut capturer,scale_factor);
            if res == false {
                eprintln!("1.5 Capture error");
                continue;
            }
            let lock = SEND_STATE.lock().unwrap();
            if !lock.is_selecting_area && lock.frame.is_some(){
                let frame = lock.frame.clone().unwrap();
                frame_id_clone.fetch_add(1, Ordering::SeqCst);
                if encode_tx.send((frame.0,frame.1,frame.2,frame_id_clone.load(Ordering::SeqCst))).is_err() {
                    eprintln!("Error sending frame to encoding pool");
                    break;
                }
            }
            drop(lock);
            duration = duration + timer_start.elapsed();
            i = i + 1;
            let duration_mean = duration/i;
            println!("1.4 Capture thread duration: {:?}", duration_mean);
            timer_start = Instant::now();
            thread::sleep(Duration::from_millis(0));
        }
        println!("1.5 Capture Thread terminated");
    });

    let (net_send_tx, mut net_send_rx) = mpsc::channel(10);
    let tx_clone = net_send_tx.clone();

    thread::spawn( move || {
        while !END_SEND_STATE.load(Ordering::Relaxed) {
            let mut timer = Instant::now();
            while let Ok((frame, width, height, frame_num)) = encode_rx.recv() {
                let duration = timer.elapsed();
                println!("2.1 Encode Thread Waited {:?}", duration);
                if END_SEND_STATE.load(Ordering::Relaxed) {
                    break;
                }

                println!("2.2 The frame has dimension: {width}, {height}");
                let tx_clone = tx_clone.clone();
                thread::spawn( move || {
                    let frame_data = encode_frame(&frame, width, height,GPU_AVAIBLE.load(Ordering::Relaxed))
                        .expect("Failed to encode frame");

                    let timer2 = Instant::now();
                    let chunks = encode_frame_as_chunks(&frame_data, MAX_PACKET_SIZE - 20);
                    let duration2 = timer2.elapsed();
                    println!("2.3 Chunk creation lasted {:?}", duration2);
                    if let Err(e) = tx_clone.blocking_send((chunks,frame_num, width,height)){
                        eprintln!("Error sending encoded frame: {:?}", e);
                    }
                });
                let duration = timer.elapsed();
                println!("2.4 Encoding sub-task duration {:?}", duration);
                timer = Instant::now();
            }
        }
        println!("2.5 Encoding thread terminated.");
    });

    let mut timer = Instant::now();
    while let Some((chunks, frame_id, width, height)) = net_send_rx.recv().await {
        let duration = timer.elapsed();
        println!("3.0 Sending waited: {:?}", duration);
        timer = Instant::now();
        println!("3.1 Received {} chunks of frame {}", chunks.len(), frame_id);

        if num_clients.load(Ordering::Relaxed)== 0 {
            continue;
        }
        if notify_pause.load(Ordering::Relaxed) {
            println!("3.2 Sending task Paused.");
            continue;
        }
        if END_SEND_STATE.load(Ordering::Relaxed) {
            net_send_rx.close();
            println!("3.2 Sending task terminated.");
            break;
        }
        let total_chunks = chunks.len() as u32;
        for (chunk_index, chunk) in chunks.iter().enumerate() {
            if num_clients.load(Ordering::Relaxed)==0 {
                break;
            }
            let mut packet = Vec::new();
            packet.extend_from_slice(&frame_id.to_be_bytes()); // Frame ID
            packet.extend_from_slice(&(width as u32).to_be_bytes());
            packet.extend_from_slice(&(height as u32).to_be_bytes());
            packet.extend_from_slice(&total_chunks.to_be_bytes()); // Total chunks
            packet.extend_from_slice(&(chunk_index as u32).to_be_bytes()); // Sequence number
            packet.extend_from_slice(&chunk);

            println!(
                "3.2 Sending chunk {}/{total_chunks} of frame {frame_id} with dimension {width} x {height}. \
                Chunk size: {} bytes",
                chunk_index+1,
                chunk.len(),
            );

            let clients_guard = clients.read().await;
            let mut client_to_remove = Vec::new();
            for (i, client) in clients_guard.iter().enumerate() {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
                match client.try_write(&packet) {
                    Ok(_) => {
                        let datetime = DateTime::<Utc>::from(SystemTime::UNIX_EPOCH + Duration::from_millis(now as u64));
                        println!("3.3 Set From {:?} to {:?} \n at {datetime}", client.local_addr(), client.peer_addr());
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::BrokenPipe => {
                        eprintln!("3.3 Broken pipe error for client {:?}: {:?}", client.peer_addr(), e);
                        client_to_remove.push(i);
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        eprintln!("3.3 Would block error for client {:?}: {:?}", client.peer_addr(), e);
                    }
                    Err(e) => {
                        eprintln!("3.3 Unexpected error for client {:?}: {:?}", client.peer_addr(), e);
                        client_to_remove.push(i);
                    }
                }
            }

            drop(clients_guard);
            if !client_to_remove.is_empty() {
                let mut clients_guard = clients.write().await;
                for i in client_to_remove{
                    let _ = clients_guard[i].shutdown().await;
                    println!("3.4 Removed client: {:?}", clients_guard.swap_remove(i).peer_addr());
                    num_clients.fetch_sub(1, Ordering::Relaxed);
                    println!("3.4 num clients = {}", num_clients.load(Ordering::Relaxed));
                }
            }

        }
        let duration = timer.elapsed();
        println!("3.5 Sending all chunks of frame {} in {:?}", frame_id, duration);
        timer = Instant::now();
    }
    println!("4.1 Start  terminating procedure");
    let mut packet = Vec::new();
    let total_chunks: u32 = 0;
    let chunk_index:u32 = 0;
    let frame_id2 = frame_id.load(Ordering::Relaxed);
    packet.extend_from_slice(&frame_id2.to_be_bytes()); // Frame ID
    packet.extend_from_slice(&0u32.to_be_bytes());
    packet.extend_from_slice(&0u32.to_be_bytes());
    packet.extend_from_slice(&total_chunks.to_be_bytes()); // Total chunks
    packet.extend_from_slice(&chunk_index.to_be_bytes()); // Sequence number
    let clients_guard = clients.read().await;
    for client in clients_guard.iter() {
        if let Err(e) = client.try_write(&packet) {
            eprintln!("4.2 Error sending Terminate packet to client {:?}: {:?}", client.peer_addr(),e);
        } else {
            println!("4.2 Sending Terminate packet to {:?}", client.peer_addr());
        }
    }
    drop(clients_guard);
    notify_end.notify_waiters();
    let mut clients_guard = clients.write().await;
    for client in clients_guard.iter_mut() {
        num_clients.fetch_sub(1, Ordering::Relaxed);
        println!("4.4 Shooting down client {:?} , {}", client.peer_addr(), client.shutdown().await.is_ok());
    }
    clients_guard.clear();
    drop(clients_guard);
    drop(net_send_tx);
    println!("4.5 Sending terminate.");
    Ok(())
}

#[cfg(any(target_os = "windows", target_os="linux"))]
fn get_capturer(display_num: usize) -> Capturer {
    if display_num == 0 {
        Capturer::new(
            Display::primary().unwrap()
        ).expect("Failed to create capturer")
    } else {
        Capturer::new(
            Display::all()
                .expect("Failed to get displays")
                .remove(display_num)
        ).expect("Failed to create capturer")
    }
}

#[cfg(any(target_os = "windows", target_os="linux"))]
fn capture_frame(capturer: &mut Capturer, scale_factor: f32) -> bool{
    let frame_width = capturer.width();
    let frame_height = capturer.height();
    let mut send_state = SEND_STATE.lock().expect("Couldn't get mutex lock");
    let is_blank = send_state.is_blank_screen;
    let selected_area = send_state.selected_area;
    let new_frame = if is_blank {
        Some(RgbaImage::from_pixel(frame_width as u32, frame_height as u32, Rgba([255, 255, 255, 255])))
    }
    else {
        let frame = match capturer.frame() {
            Ok(frame) => {
                let image = RgbaImage::from_raw(frame_width as u32, frame_height as u32, frame.to_vec()).unwrap();
                Some(image)
            },
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                // Retry after a brief delay to let the system provide a new frame
                eprintln!("Capture block: {:?}", error);
                thread::sleep(Duration::from_millis(10));
                None
            }
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {
                // Retry after a brief delay to let the system provide a new frame
                eprintln!("Monitor not found: {:?}", error);
                MONITOR_LOST.store(true, Ordering::Relaxed);

                None
            }
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                // Retry after a brief delay to let the system provide a new frame
                eprintln!("Invalid Data: {:?}", error);
                MONITOR_LOST.store(true, Ordering::Relaxed);

                None
            }
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                // Retry after a brief delay to let the system provide a new frame
                eprintln!("Invalid_data: {:?}", error);
                None
            }
            Err(error) => {
                eprintln!("Error capturing frame: {:?}", error);
                None
            }
        };
        frame
    };

    if new_frame.is_some() {
        let mut new_frame = new_frame.unwrap();
        if selected_area.is_some() {
            new_frame = crop_frame(new_frame, selected_area.unwrap(), scale_factor);
        }
        let send_width = new_frame.width() as usize;
        let send_height = new_frame.height() as usize;
        if send_width*send_height*4 > new_frame.len(){
            println!("Sending frame width {} and height {}", send_width, send_height);
            println!("Frame size {}", new_frame.len());
            false;
        }
        send_state.frame = Some((new_frame.to_vec(), send_width, send_height));
        true
    } else {
        false
    }
}

#[cfg(target_os = "windows")]
fn encode_frame(frame: &[u8], width: usize, height: usize, gpu_available: bool) -> Result<Vec<u8>, Box<dyn Error>> {
    let new_width = if width > 1920 { 1920 } else { width };
    let new_height = if height > 1080 { 1080 } else { height };
    println!("2.3 The frame new dimension: {width}, {height}");
    let timer = Instant::now();
    let mut ffmpeg = if gpu_available {
        Command::new("ffmpeg").args(&[
            "-f", "rawvideo",
            "-pix_fmt", "bgra",
            "-s", &format!("{}x{}", width, height),
            "-color_range", "mpeg",
            "-hwaccel", "cuda",
            "-i", "-",
            "-vf", &format!("scale={}x{}", new_width, new_height),
            "-c:v", "hevc_nvenc",
            "-preset", "fast",
            "-f", "hevc",
            "-loglevel", "error",
            "-",
        ]).stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()?
    }
    else {
        Command::new("ffmpeg").args(&[
            "-f", "rawvideo",
            "-pix_fmt", "bgra",
            "-s", &format!("{}x{}", width, height),
            "-color_range", "mpeg",
            "-i", "-",
            "-vf", &format!("scale={}x{}", new_width, new_height),
            "-c:v", "libx265",
            "-preset", "fast",
            "-f", "hevc",
            "-loglevel", "error",
            "-",
        ]).stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()?
    };

    // Write frame data to ffmpeg's stdin
    if let Some(mut stdin) = ffmpeg.stdin.take() {
        stdin.write_all(frame)?;
    }
    let output = ffmpeg.wait_with_output()?;
    if output.status.success() {
        let duration = timer.elapsed();
        println!("2.2 Encoding of frame duration {:?}", duration);
        Ok(output.stdout)
    } else {
        Err("Failed to encode frame with FFmpeg".into())
    }
}
#[cfg(target_os = "linux")]
fn encode_frame(frame: &[u8], width: usize, height: usize, gpu_available: bool) -> Result<Vec<u8>, Box<dyn Error>> {
    let new_width = if width > 1920 { 1920 } else { width };
    let new_height = if height > 1080 { 1080 } else { height };
    println!("2.3 The frame new dimension: {width}, {height}");
    let mut ffmpeg = Command::new("ffmpeg").args(&[
        "-f", "rawvideo",
        "-pix_fmt", "bgra",
        "-s", &format!("{}x{}", width, height),
        "-color_range", "mpeg",
        "-i", "-",    // Read raw frame from stdin
        "-vf", &format!("scale={}x{}", new_width, new_height),
        "-c:v", "libx265",
        "-preset", "fast",
        "-f", "hevc",
        "-loglevel", "error",
        "-",  // Output to stdout
    ]).stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()?;

    // Write frame data to ffmpeg's stdin
    if let Some(mut stdin) = ffmpeg.stdin.take() {
        stdin.write_all(frame)?;
    }

    let output = ffmpeg.wait_with_output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!(
            "Failed to encode frame with FFmpeg: {}",
            String::from_utf8_lossy(&output.stderr)
        ).into())
    }
}
#[cfg(target_os = "macos")]
fn get_capturer(display_num: usize) -> CGDisplay {
    let mut display_ids: [CGDirectDisplayID; 10] = [0 as CGDirectDisplayID; 10];
    let max_displays = 10;
    // Ottieni la lista degli ID dei display attivi
    let mut display_count: u32 = 0;
    unsafe {
        CGGetActiveDisplayList(max_displays, display_ids.as_mut_ptr(), &mut display_count);
    }
    if display_num >= display_count as usize {
        eprintln!("Display index out of bounds");
        return CGDisplay::main();
    }

    let display_id = display_ids[display_num];
    CGDisplay::new(display_id)
}
#[cfg(target_os = "macos")]
fn capture_frame(capturer: &mut CGDisplay, scale_factor: f32)-> bool{
    let mut frame_width = 0;
    let mut frame_height = 0;
    let mut send_state = SEND_STATE.lock().expect("Couldn't get mutex lock");
    let is_blank = send_state.is_blank_screen;
    let selected_area = send_state.selected_area;
    let new_frame:Option<RgbaImage> = match capturer.image() {
        None => {
            eprintln!("Capture failed");
            if capturer.is_online(){
                MONITOR_LOST.store(true, Ordering::Relaxed);
            }
            thread::sleep(Duration::from_millis(10));
            None
        }
        Some(frame) => {
            frame_width = frame.width();
            frame_height = frame.height();
            let data = frame.data().to_vec();
            let frame = if is_blank {
                Some(RgbaImage::from_pixel(frame_width as u32, frame_height as u32, Rgba([255, 255, 255, 255])))
            } else {
                let mut image = RgbaImage::from_raw(frame_width as u32, frame_height as u32, data.to_vec()).unwrap();
                for pixel in image.chunks_mut(4) {
                    if pixel.len() == 4 {
                        let r = pixel[0];
                        let b = pixel[2];
                        pixel[0] = b; // Swap Red and Blue channels
                        pixel[2] = r;
                    }
                }
                Some(image)
            };
            frame
        }
    };

    if new_frame.is_some(){
        let mut new_frame = new_frame.unwrap();
        if selected_area.is_some(){
            new_frame = crop_frame(new_frame, selected_area.unwrap(), scale_factor);
        }

        if frame_width*frame_height*4 > new_frame.len(){
            println!("Sending frame width {} and height {}", frame_width, frame_height);
            println!("Frame size {}", new_frame.len());
            false;
        }
        send_state.frame = Some((new_frame.to_vec(), frame_width, frame_height));
        true
    } else {
        false
    }
}
#[cfg(target_os = "macos")]
fn encode_frame(frame: &[u8], width: usize, height: usize, gpu_available:bool) -> Result<Vec<u8>, Box<dyn Error>> {
    let new_width = if width > 1920 { 1920 } else { width };
    let new_height = if height > 1080 { 1080 } else { height };
    println!("2.3 The frame new dimension: {width}, {height}");
    let mut ffmpeg = if gpu_available {
        Command::new("ffmpeg").args(&[
            "-f", "rawvideo",
            "-pix_fmt", "bgra",
            "-s", &format!("{}x{}", width, height),
            "-i", "-",
            "-vf", &format!("scale={}x{}", new_width, new_height),
            "-c:v", "hevc_videotoolbox",
            "-f", "hevc",
            "-loglevel", "error",
            "-",
        ]).stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()?
    }
    else {
        Command::new("ffmpeg").args(&[
            "-f", "rawvideo",
            "-pix_fmt", "bgra",
            "-s", &format!("{}x{}", width, height),
            "-color_range", "mpeg",
            "-i", "-",
            "-vf", &format!("scale={}x{}", new_width, new_height),
            "-c:v", "libx265",
            "-preset", "fast",
            "-f", "hevc",
            "-loglevel", "error",
            "-",
        ]).stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()?
    };

    // Write frame data to ffmpeg's stdin
    if let Some(mut stdin) = ffmpeg.stdin.take() {
        stdin.write_all(frame)?;
    }

    let output = ffmpeg.wait_with_output()?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err("Failed to encode frame with FFmpeg".into())
    }
}
fn crop_frame(frame:RgbaImage, selected_area: Rect, scale_factor:f32) -> RgbaImage {
    let start_x = (selected_area.left_top().x*scale_factor) as u32;
    let start_y = (selected_area.left_top().y*scale_factor) as u32;

    let cropped_width = (selected_area.width()*scale_factor) as u32;
    let cropped_height = (selected_area.height()*scale_factor) as u32;

    let mut binding = frame.clone();
    let cropped = imageops::crop(
        &mut binding,  // Clona l'immagine perché crop muta l'originale
        start_x,
        start_y,
        cropped_width,
        cropped_height,
    );

    // Converti il risultato in un nuovo RgbaImage
    cropped.to_image()
}
fn encode_frame_as_chunks(frame: &[u8], chunk_size: usize) -> Vec<Vec<u8>> {
    (0..frame.len())
        .step_by(chunk_size)
        .map(|start| {
            let end = std::cmp::min(start + chunk_size, frame.len());
            frame[start..end].to_vec()
        })
        .collect()
}