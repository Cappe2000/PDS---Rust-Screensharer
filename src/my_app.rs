pub mod my_app {
    use crate::app_state::app_state::AppState;
    use crate::general::{bgr_to_rgb, draw_shape, get_ip_and_port, install_ffmpeg, is_ffmpeg_installed, shape_contains_point, vec_u8_to_texture, Mode, Shape};
    use crate::receive::{multicast_receiver, END_RECEIVE_STATE};
    use crate::send::multicast_caster;
    use crate::send::{END_SEND_STATE, MONITOR_CHANGE, MONITOR_LOST, PAUSE_STATE, SEND_STATE};
    use chrono::Local;
    use directories::UserDirs;
    use eframe::emath::{Align2, Pos2, Rect};
    use eframe::epaint::{FontFamily, TextureHandle};
    use eframe::CreationContext;
    use egui::load::SizedTexture;
    use egui::{Align, Image, Key, Order, RichText, TextEdit, Vec2};
    use egui::{Color32, ColorImage, Context, Direction, DragValue, Frame, InputState, Layout, Ui};
    use egui::{FontId, Label, Response, ScrollArea, Sense, Stroke};
    use image::GenericImageView;
    use once_cell::sync::Lazy;
    use scrap::Display;
    use std::process::{Command, Stdio};
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};
    use std::thread;

    pub struct MyApp{
        state: Arc<Mutex<AppState>>, // Store the state as an Arc<Mutex<AppState>>
        rounding: f32,
        logo_texture: TextureHandle,
        app_name: String,
        is_ffmpeg: Option<bool>
    }
    pub static INSTALLED: Lazy<Arc<Mutex<Option<bool>>>> = Lazy::new(|| Arc::new(Mutex::new(Some(false))));
    impl eframe::App for MyApp {
        fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
            let mut state_lock = self.state.lock().expect("Failed to lock state");
            let state = &mut *state_lock;
            let scale_factor = ctx.pixels_per_point();
            if self.is_ffmpeg.is_none(){
                self.is_ffmpeg = Some(false);
                let installed_clone = Arc::clone(&INSTALLED);
                thread::spawn(
                    move || {
                        let install = install_ffmpeg();
                        let mut installed = installed_clone.lock().unwrap();
                        if install.is_err() {
                            eprintln!("{}", install.unwrap_err());
                            *installed = None;
                        } else {
                            *installed = Some(true);
                        }
                    }
                );
            }
            else if self.is_ffmpeg.unwrap() == true {
                let installed_clone = Arc::clone(&INSTALLED);
                let mut installed = installed_clone.lock().unwrap();
                *installed = Some(true);
            }
            if ctx.style().visuals.dark_mode{
                state.text_color = Color32::WHITE;
                state.text_color_unselected = Color32::WHITE;
                state.button_color = Color32::BLACK;
                state.bg_color = Color32::DARK_GRAY;
            }
            else {
                state.text_color = Color32::WHITE;
                state.text_color_unselected = Color32::from_rgb(39,101,248);
                state.button_color = Color32::LIGHT_GRAY;
                state.button_color_selected = Color32::from_rgb(39,101,248);
                state.bg_color = Color32::WHITE;
            }

            if MONITOR_LOST.load(Ordering::Relaxed) {
                state.mode = Some(Mode::MonitorLost);
                if state.monitor.is_some(){
                    state.old_monitor = Some(state.monitor.unwrap().2);

                }
                state.monitor = None;
                MONITOR_LOST.store(false, Ordering::Relaxed);
                ctx.request_repaint();
            }
            match state.mode {
                None => {
                    ctx.style_mut(|style| {
                        style.visuals.window_fill = state.bg_color;
                        style.visuals.panel_fill = state.bg_color;
                    });
                    ctx.send_viewport_cmd(egui::ViewportCommand::EnableButtons {
                        close: true,
                        minimized: true,
                        maximize: false,
                    });
                    ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                    ctx.send_viewport_cmd(
                        egui::ViewportCommand::InnerSize(
                            Vec2::new((Display::primary().unwrap().height() as f32)/3.0,
                                      (Display::primary().unwrap().height() as f32)/3.0))
                    );
                }
                Some(Mode::Sender) => {
                    ctx.style_mut(|style| {
                        style.visuals.window_fill = state.bg_color;
                        style.visuals.panel_fill = state.bg_color;
                    });
                    ctx.send_viewport_cmd(egui::ViewportCommand::EnableButtons {
                        close: true,
                        minimized: false,
                        maximize: false,
                    });
                    if state.is_drawing_mode || state.is_selecting_area {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                    }
                    else {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                        let y = 3.0*(state.monitor.unwrap().1)/15.0;
                        ctx.send_viewport_cmd(
                            egui::ViewportCommand::InnerSize(
                                Vec2::new((state.monitor.unwrap().1)/2.0, y)
                            )
                        );
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                }
                Some(Mode::Receiver) => {
                    ctx.style_mut(|style| {
                        style.visuals.window_fill = state.bg_color;
                        style.visuals.panel_fill = state.bg_color;
                    });
                    ctx.send_viewport_cmd(egui::ViewportCommand::EnableButtons {
                        close: true,
                        minimized: true,
                        maximize: true,
                    });
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
                }
                Some(Mode::MonitorLost) => {
                    ctx.request_repaint();
                    ctx.send_viewport_cmd(
                        egui::ViewportCommand::InnerSize(
                            Vec2::new((Display::primary().unwrap().height() as f32)/3.0,
                                      (Display::primary().unwrap().height() as f32)/3.0))
                    );
                    ctx.style_mut(|style| {
                        style.visuals.window_fill = state.bg_color;
                        style.visuals.panel_fill = state.bg_color;
                    });
                    ctx.send_viewport_cmd(egui::ViewportCommand::EnableButtons {
                        close: true,
                        minimized: true,
                        maximize: false,
                    });
                    ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                }
            }
            if state.is_exiting {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }

            self.update_control_mode(state, scale_factor, ctx);
            // Check if we need to request a repaint
            if state.new_frame_received.load(Ordering::SeqCst) {
                ctx.request_repaint();
            }
        }
        fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
            egui::Rgba::TRANSPARENT.to_array()
        }
    }

    impl MyApp{
        pub fn new(initial_state: Arc<Mutex<AppState>>,
                   screen_texture: Option<TextureHandle>,
                   rounding:f32,
                   cc: &CreationContext,
                   app_name: String) -> Self
        {
            let image = image::load_from_memory(include_bytes!("../resources/Symbol.png")).expect("Failed to load image");

            let (width, height) = image.dimensions();

            let rgba_image = image.to_rgba8();
            let image_data = rgba_image.as_flat_samples();

            let color_image = ColorImage::from_rgba_unmultiplied(
                [width as usize, height as usize],
                image_data.as_slice(),
            );
            let texture = cc.egui_ctx.load_texture("Logo", color_image, Default::default());
            let ffmpeg = if is_ffmpeg_installed() {
                Some(true)
            } else {
                None
            };
            Self {
                state: initial_state,
                rounding,
                logo_texture: texture,
                app_name,
                is_ffmpeg : ffmpeg,
            }
        }
        fn main(&self, ui: &mut Ui, screen_size: Rect, state: &mut AppState) {

            let offset = Vec2::new(screen_size.width()/30.0, screen_size.height()/30.0);

            let image = Image::new(&self.logo_texture)
                .rounding(self.rounding)
                .maintain_aspect_ratio(true);
            let image = image.max_size(Vec2::new(offset.y*10.0,offset.y*10.0));

            let app_text = RichText::new(self.app_name.clone())
                .color(state.text_color_unselected)
                .size(offset.y*3.0)
                .strong();
            let send_text = RichText::new("Send")
                .color(state.text_color)
                .size(offset.y*1.5);
            let send_button = egui::Button::new(send_text)
                .fill(state.button_color_selected)
                .min_size(Vec2::new(offset.x*12.5,offset.y*2.5))
                .rounding(self.rounding);

            let receive_text = RichText::new("Receive")
                .color(state.text_color)
                .size(offset.y*1.5);
            let receive_button = egui::Button::new(receive_text)
                .fill(state.button_color_selected)
                .min_size(Vec2::new(offset.x*12.5,offset.y*2.5))
                .rounding(self.rounding);

            let exit_text = RichText::new("Exit")
                .color(Color32::WHITE)
                .size(offset.y);
            let exit_button = egui::Button::new(exit_text)
                .fill(Color32::RED)
                .min_size(Vec2::new(offset.x*10.0,offset.y*2.0))
                .rounding(self.rounding);

            ui.vertical_centered_justified(|ui| {
                    ui.add_space(offset.y);
                    ui.add(image);
                    ui.add_space(offset.y);
                    ui.label(app_text);
                    ui.add_space(offset.y);

                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::top_down(Align::Center), |ui| {
                            let installed = INSTALLED.lock().unwrap();
                            if installed.is_none() {
                                let text = RichText::new("Impossible to Install FFMPEG")
                                    .color(state.text_color_unselected)
                                    .size(offset.y)
                                    .strong();
                                ui.label(text);
                            }
                            else {
                                let installed = installed.unwrap();
                                if installed {
                                    if ui.add(send_button).clicked() {
                                        state.is_main_view = false;
                                        state.is_sender_view = true;
                                        let ip = get_ip_and_port();
                                        if ip.is_some() {
                                            let ip = ip.unwrap();
                                            state.address = ip.0;
                                        }
                                        state.monitor = Some((Display::primary().unwrap().width() as f32,
                                                              Display::primary().unwrap().height() as f32,
                                                              0));
                                    }
                                    ui.add_space(offset.y/3.0);
                                    if ui.add(receive_button).clicked() {
                                        let ip = get_ip_and_port();
                                        if ip.is_some() {
                                            let ip = ip.unwrap();
                                            state.address = ip.0;
                                        }
                                        state.is_main_view = false;
                                        state.is_receiver_view = true;
                                    }
                                }
                                else {
                                    let text = RichText::new("Waiting for component installation")
                                        .color(state.text_color_unselected)
                                        .size(offset.y)
                                        .strong();
                                    ui.label(text);
                                }
                            }
                            drop(installed);
                        });
                    });
                    ui.add_space(offset.y*2.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                            if ui.add(exit_button).clicked() {
                                state.is_main_view = false;
                                state.is_receiver_view = false;
                                state.is_exiting = true;
                                END_RECEIVE_STATE.store(true, Ordering::Relaxed);
                            }
                        })
                    })
                });

        }
        fn sender_menu_view(&self, ui: &mut Ui, state: &mut AppState,  ctx: &Context, scale_factor: f32) {
            let screen_size = ctx.screen_rect();
            let offset = Vec2::new(screen_size.width()/30.0, screen_size.height()/30.0);
            let start_text = RichText::new("Start Casting")
                .color(state.text_color)
                .size(offset.y);
            let start_button = egui::Button::new(start_text)
                .fill(state.button_color_selected)
                .rounding(self.rounding)
                .min_size(Vec2::new(offset.x*20.0,offset.y*3.0));

            let cancel_text = RichText::new("Cancel")
                .color(Color32::DARK_GRAY)
                .size(offset.y);
            let cancel_button = egui::Button::new(cancel_text)
                .fill(Color32::LIGHT_GRAY)
                .rounding(self.rounding)
                .min_size(Vec2::new(offset.x*10.0,offset.y*2.5));

            let title_text = RichText::new("Cast Settings")
                .color(state.text_color_unselected)
                .strong()
                .size(offset.y*2.5);

            let monitor_text = RichText::new("Select Monitor:")
                .color(state.text_color_unselected)
                .strong()
                .size(offset.y*1.5);

            ui.vertical_centered(|ui| {
                ui.add_space(offset.y);
                ui.label(title_text); //Page Title
                ui.add_space(offset.y);
                ui.horizontal(|ui| {
                    ui.add_space(offset.x);
                    let text = RichText::new("Address: ")
                        .color(state.text_color_unselected)
                        .size(offset.y);
                    let text_label = Label::new(text)
                        .halign(Align::Center);
                    ui.add(text_label);
                    ui.add_space(offset.x/2.0);
                    let text_field = TextEdit::singleline(&mut state.address)
                        .frame(true)
                        .text_color(state.text_color_unselected)
                        //.desired_width(ctx.screen_rect().width()-offset.x)
                        .font(FontId::new(offset.y,FontFamily::Proportional));
                    ui.add(text_field);
                }); // Address
                ui.add_space(offset.y);
                ui.horizontal(|ui| {
                    ui.add_space(offset.x);
                    let text = RichText::new("Port:")
                        .color(state.text_color_unselected)
                        .size(offset.y);
                    let text_label = Label::new(text);
                    ui.add(text_label);
                    ui.add_space(offset.x);
                    let text_field = DragValue::new(&mut state.port);
                    ui.add(text_field);
                }); // Port
                ui.add_space(offset.y);
                ui.horizontal(|ui| {
                    ui.add_space(offset.x);
                    ui.label(monitor_text);
                }); // Monitor Label
                ui.add_space(offset.y);
                ScrollArea::horizontal()
                    .animated(true)
                    .drag_to_scroll(true)
                    .enable_scrolling(true)
                    .hscroll(true)
                    .vscroll(false)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let monitors = Display::all().unwrap();
                            for i in 0..monitors.len(){
                                ui.add_space(offset.x);
                                let text = "Monitor ".to_string() + &*(i + 1).to_string();
                                let mut color = state.button_color;
                                let mut text_color = state.text_color_unselected;
                                if i == state.monitor.unwrap().2 {
                                    color = state.button_color_selected;
                                    text_color = state.text_color;
                                }
                                let text = RichText::new(text)
                                    .color(text_color)
                                    .size(offset.y);
                                let button = egui::Button::new(text)
                                    .fill(color)
                                    .rounding(self.rounding)
                                    .stroke(Stroke::new(1.0, Color32::GRAY))
                                    .min_size(Vec2::new(offset.x*10.0,offset.y*2.0));
                                if ui.add(button).clicked(){
                                    state.monitor = Some((monitors[i].width() as f32,
                                                          monitors[i].height() as f32,
                                                          i));
                                };
                            }
                        });
                    }); // Monitors Button
                ui.add_space(offset.y);
                ui.horizontal(|ui| {
                    ui.add_space(offset.x*5.0);
                    if ui.add(start_button).clicked(){
                        state.mode = Some(Mode::Sender);
                        let port = state.port.clone();
                        let multicast_address_sender = state.address.clone();
                        let monitor = state.monitor.clone().unwrap().2;
                        tokio::spawn(async move {
                            if let Err(e) = multicast_caster(&multicast_address_sender,
                                                             port, monitor, scale_factor).await {
                                println!("Error in caster: {}", e);
                            }
                        });
                    } ;
                }); //Start button
                ui.add_space(offset.y);
                ui.horizontal(|ui| {
                    ui.add_space(offset.x*10.0);
                    if ui.add(cancel_button).clicked() {
                        state.is_sender_view = false;
                        state.is_main_view = true;
                    }
                })// Cancel Button
            });
        }
        fn sender_view(&self, ui: &mut Ui, state: &mut AppState, offset: f32) {
            let size_y = offset/2.5;
            let mut send_state = SEND_STATE.lock()
                .expect("Failed to lock SEND_SEND_STATE");
            send_state.is_selecting_area = state.is_selecting_area;
            //Pause Command
            let  color_pause = if send_state.is_paused {
                state.button_color_selected
            }
            else {
                state.button_color
            };
            let pause_text = if send_state.is_paused {
                RichText::new(" Play ")
                    .color(state.text_color)
                    .size(size_y *0.75)
                    .strong()
            }
            else {
                RichText::new(" Pause ")
                    .color(state.text_color_unselected)
                    .size(size_y *0.75)
            };
            let pause_button = egui::Button::new(pause_text)
                .fill(color_pause)
                .rounding(self.rounding);

            //Blank Command
            let blank_text = if !send_state.is_blank_screen {
                RichText::new(" Blank ")
                    .color(state.text_color_unselected)
                    .size(size_y *0.75)
            } else {
                RichText::new(" Blank ")
                    .color(state.text_color)
                    .size(size_y *0.75)
                    .strong()
            };
            let color_blank = if send_state.is_blank_screen {
                state.button_color_selected
            } else { 
                state.button_color 
            };
            let blank_button = egui::Button::new(blank_text)
                .fill(color_blank)
                .rounding(self.rounding);

            //Draw Command
            let mut draw_text = RichText::new(" Draw Mode ")
                .color(state.text_color_unselected)
                .size(size_y *0.75);
            let mut color_draw = state.button_color;
            if state.is_drawing_mode {
                color_draw = state.button_color_selected;
                draw_text = RichText::new(" Draw Mode ")
                    .color(state.text_color)
                    .size(size_y *0.75)
                    .strong();
            }
            let draw_button = egui::Button::new(draw_text)
                .fill(color_draw)
                .rounding(self.rounding);

            //Select Area Command
            let select_area_text = if state.is_sending_select_area || state.is_selecting_area {
                RichText::new(" Select Area ")
                    .color(state.text_color)
                    .size(size_y *0.75)
                    .strong()
            } else {
                RichText::new(" Select Area ")
                    .color(state.text_color_unselected)
                    .size(size_y *0.75)
            };
            let select_area_color = if state.is_sending_select_area || state.is_selecting_area {
                state.button_color_selected
            } else {
                state.button_color
            };
            let select_area_button = egui::Button::new(select_area_text)
                .fill(select_area_color)
                .rounding(self.rounding);

            //End Command
            let end_text = RichText::new(" End ")
                .color(Color32::WHITE)
                .size(size_y *0.75)
                .strong();
            let end_button = egui::Button::new(
                end_text)
                .fill(Color32::RED)
                .rounding(self.rounding);

            ui.vertical_centered_justified(|ui| {
                ui.horizontal_centered(|ui| {
                    if ui.add(pause_button).clicked() {
                        send_state.is_paused = !send_state.is_paused;
                        send_state.is_blank_screen = false;
                        let (lock, cvar) = &**PAUSE_STATE;
                        let mut paused = lock.lock().unwrap();
                        *paused = send_state.is_paused;
                        cvar.notify_all();
                        drop(paused);
                    }
                    if ui.add(blank_button).clicked() {
                        send_state.is_blank_screen = !send_state.is_blank_screen;
                        send_state.is_paused = false;
                    }
                    if ui.add(draw_button).clicked() {
                        state.is_drawing_mode = !state.is_drawing_mode;
                        if state.selected_area == None {
                            state.is_selecting_area = false;
                        }
                    }
                    if ui.add(select_area_button).clicked() {
                        state.is_drawing_mode = false;
                        if state.selected_area == None && !state.is_sending_select_area {
                            state.is_selecting_area = !state.is_selecting_area;
                            send_state.is_selecting_area = state.is_selecting_area;
                        }
                        if state.is_sending_select_area {
                            send_state.selected_area = None;
                            state.is_sending_select_area = false;
                            state.selected_area = None;
                            state.start_pos = None;
                        }
                    }
                    if ui.add(end_button).clicked() {
                        state.reset();
                        END_SEND_STATE.store(true,Ordering::Relaxed);
                    }
                });
                drop(send_state);
            });

        }
        fn receiver_menu_view(&self, ui: &mut Ui, state: &mut AppState, ctx: &Context) {
            let screen_size = ctx.screen_rect();
            let offset = Vec2::new(screen_size.width()/30.0, screen_size.height()/30.0);

            let title_text = RichText::new("Joining Settings")
                .color(state.text_color_unselected)
                .strong()
                .size(offset.y*2.5);

            let start_text = RichText::new("Join")
                .color(state.text_color)
                .size(offset.y);
            let start_button = egui::Button::new(start_text)
                .fill(state.button_color_selected)
                .rounding(self.rounding)
                .min_size(Vec2::new(offset.x*20.0,offset.y*3.0));

            let cancel_text = RichText::new("Cancel")
                .color(Color32::DARK_GRAY)
                .size(offset.y);
            let cancel_button = egui::Button::new(cancel_text)
                .fill(Color32::LIGHT_GRAY)
                .rounding(self.rounding)
                .min_size(Vec2::new(offset.x*10.0,offset.y*2.5));

            ui.vertical_centered_justified(|ui| {
                ui.add_space(offset.y);
                ui.label(title_text);
                ui.add_space(offset.y);
                ui.horizontal(|ui| {
                    ui.add_space(offset.x);
                    let text = RichText::new("Address: ")
                        .color(state.text_color_unselected)
                        .size(offset.y);
                    let text_label = Label::new(text)
                        .halign(Align::Center);
                    ui.add(text_label);
                    ui.add_space(offset.x/2.0);
                    let text_field = TextEdit::singleline(&mut state.address)
                        .frame(true)
                        .text_color(state.text_color_unselected)
                        .font(FontId::new(offset.y,FontFamily::Proportional));
                    ui.add(text_field);
                }); // Address
                ui.add_space(offset.y);
                ui.horizontal(|ui| {
                    ui.add_space(offset.x);
                    let text = RichText::new("Port:")
                        .color(state.text_color_unselected)
                        .size(offset.y);
                    let text_label = Label::new(text);
                    ui.add(text_label);
                    ui.add_space(offset.x);
                    let text_field = DragValue::new(&mut state.port);
                    ui.add(text_field);
                }); // Port
                ui.add_space(offset.y);
                ui.horizontal(|ui| {
                    ui.add_space(offset.x*5.0);
                    if ui.add(start_button).clicked(){
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                        state.mode = Some(Mode::Receiver);
                        state.is_main_view = false;

                        let port = state.port;
                        let multicast_address_receiver = state.address.clone();
                        let state_clone = Arc::clone(&self.state);
                        let ctx_clone = Arc::new(ctx.clone());
                        END_RECEIVE_STATE.store(false, Ordering::Relaxed);
                        tokio::spawn(async move {
                            if let Err(e) = multicast_receiver(&multicast_address_receiver, port, state_clone, ctx_clone).await {
                                eprintln!("Error in receiver: {}", e);
                            }
                        });
                    }
                });// Join Button
                ui.add_space(offset.y);
                ui.horizontal(|ui| {
                    ui.add_space(offset.x*10.0);
                    if ui.add(cancel_button).clicked() {
                        state.is_receiver_view = false;
                        state.is_main_view = true;
                    }
                })// Cancel Button
            });
        }
        fn receive_view(&self, ui: &mut Ui, state: &mut AppState) {
            // Record Button
            let record_text = if state.is_recording {
                RichText::new("Stop Recording")
                    .color(state.text_color)
            } else {
                RichText::new("Start Recording")
                    .color(state.text_color_unselected)
            };
            let record_button = egui::Button::new(record_text)
                .fill(if state.is_recording {
                    state.button_color_selected
                } else {
                    state.button_color
                })
                .rounding(self.rounding)
                .min_size(Vec2::new(200.0, 50.0));

            // End Button
            let end_text = RichText::new("End")
                .color(Color32::WHITE)
                .strong();
            let end_button = egui::Button::new(end_text)
                .fill(Color32::RED)
                .rounding(self.rounding)
                .min_size(Vec2::new(200.0, 50.0));

            ui.vertical_centered_justified(|ui| {
                ui.horizontal_centered(|ui| {
                    // Handle record button click
                    if ui.add(record_button).clicked() {
                        if state.is_recording {
                            MyApp::stop_recording(state);
                        } else if let Some(texture) = state.received_frames.last() {
                            let dimensions = texture.size_vec2();
                            MyApp::start_recording(state, dimensions.x as u32, dimensions.y as u32);
                        }
                    }

                    // Handle end button click
                    if ui.add(end_button).clicked() {
                        if state.is_recording {
                            Self::stop_recording(state);
                        }
                        state.reset();
                        END_RECEIVE_STATE.store(true, Ordering::Relaxed);
                    }
                });
            });
        }
        fn update_control_mode(& self, state: &mut AppState, scale_factor: f32, ctx: &Context) {
            match state.mode {
                None => {
                    let window = egui::CentralPanel::default()
                        .frame(Frame::default()
                            .fill(state.bg_color)
                            .rounding(0.0)
                            .inner_margin(0.0));
                    window.show(ctx, |ui| {
                        if state.is_main_view == true {
                            self.main(ui,ctx.screen_rect(),state);
                        } else if state.is_sender_view == true {
                            self.sender_menu_view(ui, state,ctx,scale_factor);
                        } else if state.is_receiver_view == true {
                            self.receiver_menu_view(ui, state, ctx);
                        }
                    });
                }
                Some(Mode::Sender) => {
                    let offset = if state.is_drawing_mode || state.is_selecting_area {
                        ctx.screen_rect().height() / 15.0
                    } else {
                        ctx.screen_rect().height()
                    };
                    if !state.is_drawing_mode && !state.is_selecting_area {
                        let view = egui::CentralPanel::default()
                            .frame(Frame::default()
                                .fill(state.bg_color)
                                .inner_margin(offset / 20.0));
                        view.show(ctx, |ui| {
                            ui.vertical_centered( |ui| {
                                let send_state = SEND_STATE.lock().unwrap();
                                if send_state.frame.is_some(){
                                    let frame = send_state.frame.clone().unwrap();
                                    let rgba_frame = bgr_to_rgb(&frame.0).clone();
                                    // Crea la texture con il frame convertito
                                    let texture = vec_u8_to_texture(ctx, rgba_frame, frame.1, frame.2);
                                    if texture.is_ok(){
                                        let texture = texture.unwrap();
                                        let image = egui::Image::new(SizedTexture::new(texture.id(), texture.size_vec2()))
                                            .maintain_aspect_ratio(true)
                                            .max_height(2.0 * offset / 3.0)
                                            .shrink_to_fit()
                                            .rounding(self.rounding);
                                        ui.add(image);
                                    } else {
                                        eprintln!("{}",texture.err().unwrap());
                                    }
                                } else if send_state.is_paused {
                                    let text = RichText::new("Pause casting")
                                        .color(Color32::WHITE)
                                        .strong();
                                    Frame::none()
                                        .fill(Color32::BLACK) // Sfondo nero
                                        .rounding(self.rounding)
                                        .show(ui, |ui| {
                                            ui.set_max_height(2.0*offset/3.0);
                                            ui.set_max_width((2.0*offset/3.0)*16.0/9.0);// Imposta l'altezza massima
                                            ui.with_layout(Layout::centered_and_justified(Direction::TopDown), |ui| {
                                                ui.label(text); // Etichetta con testo centrato
                                            });
                                        });
                                }
                                else {
                                    ui.add_space(2.0*offset/3.0);
                                }
                                ui.separator();
                                drop(send_state);
                                self.sender_view(ui, state, offset/3.0);
                            });
                        });
                    }
                    else {
                        let text = RichText::new("Toolbar")
                            .color(state.text_color_unselected);

                        let toolbar = egui::Window::new(text)
                            .max_height(offset)
                            .frame(Frame::default()
                                .fill(state.bg_color)
                                .inner_margin(offset / 10.0)
                                .rounding(self.rounding))
                            .pivot(Align2::CENTER_BOTTOM)
                            .default_pos(ctx.screen_rect().center_bottom())
                            .auto_sized();

                        toolbar.show(ctx, |ui| {
                            self.sender_view(ui, state, offset);
                        });
                    }

                    if state.is_selecting_area {
                        let panel = egui::CentralPanel::default()
                            .frame(Frame::default()
                                .fill(Color32::TRANSPARENT)
                                .rounding(0.0)
                                .inner_margin(0.0));
                        panel.show(ctx, |ui| {
                            if state.selected_area != None {
                                let rect = state.selected_area.expect("Unable to get selected area");
                                ui.painter().rect_stroke(rect, 0.0, (5.0, Color32::DARK_GRAY));
                            } else {
                                let (response, painter) = ui.allocate_painter(ctx.screen_rect().size(), Sense::click_and_drag());
                                if response.drag_started() {
                                    state.start_pos = ctx.input(|i| {
                                        println!("Posizione Iniziale: {}", i.pointer.hover_pos().unwrap());
                                        i.pointer.hover_pos()
                                    });
                                }
                                else if response.dragged() {
                                    let start_pos = state.start_pos.unwrap();
                                    let pos = ctx.input(|i| {
                                        i.pointer.hover_pos().unwrap()
                                    });
                                    painter.rect_stroke(Rect::from_two_pos(start_pos, pos),
                                                        0.0,
                                                        Stroke::new(3.0, Color32::DARK_GRAY));
                                }
                                else if response.drag_stopped() {
                                    let start_pos = state.start_pos.unwrap().clone();
                                    let pos = ctx.input(|i| {
                                        i.pointer.hover_pos().unwrap()
                                    });
                                    state.selected_area = Option::from(Rect::from_two_pos(start_pos, pos));
                                    let mut send_state = SEND_STATE.lock()
                                        .expect("Failed to lock SEND_SEND_STATE");
                                    send_state.selected_area = state.selected_area;
                                    drop(send_state);
                                    state.is_selecting_area = false;
                                    state.is_sending_select_area = true;
                                }
                            }
                        });
                    }
                    if state.is_drawing_mode == true {
                        let frame_size = if let Some(texture_handle) = state.received_frames.last() {
                            texture_handle.size_vec2()
                        } else {
                            ctx.available_rect().size() // Fallback to available window size
                        };
                        self.draw_mode(ctx, frame_size, state, offset);
                        let colors = [Color32::RED,
                            Color32::GREEN,
                            Color32::BLUE,
                            Color32::WHITE,
                            Color32::BLACK];
                        egui::Window::new("Drawing Controls")
                            .pivot(Align2::CENTER_BOTTOM)
                            .frame(Frame::default()
                                .fill(state.bg_color)
                                .inner_margin(offset / 10.0)
                                .stroke(Stroke::new(1.0, Color32::BLACK))
                                .rounding(self.rounding))
                            .default_pos(ctx.screen_rect().center_bottom() - Vec2::new(0.0, offset * 1.5))
                            .auto_sized()
                            .order(Order::Foreground)
                            .show(ctx, |ui| {
                                ui.vertical(|ui| {
                                    ui.add_space(offset / 4.0);
                                    ui.horizontal(|ui| {
                                        let radius = ui.max_rect().height() * 0.7;
                                        let offset_colors = radius / 2.0;
                                        let mut pos = Pos2::new(ui.min_rect().min.x + radius / 2.0 + offset_colors,
                                                                ui.min_rect().min.y - radius / 2.0);
                                        for color in colors {
                                            let rect = Rect::from_min_size(pos,
                                                                           Vec2::new(radius * 2.0, radius * 2.0));
                                            if color == Color32::BLACK {
                                                ui.painter().circle(pos, radius, color, Stroke::new(1.0, Color32::WHITE));
                                            } else {
                                                ui.painter().circle(pos, radius, color, Stroke::new(1.0, Color32::BLACK));
                                            }
                                            if state.current_shape_color == color {
                                                let stroke = if color == Color32::WHITE {
                                                    Stroke::new(2.0, Color32::BLACK)
                                                } else {
                                                    Stroke::new(2.0, Color32::WHITE)
                                                };
                                                ui.painter().circle_stroke(pos, radius * 0.65, stroke);
                                            }
                                            let response = ui.allocate_rect(rect, Sense::click());
                                            if response.clicked() {
                                                state.current_shape_color = color;
                                            }
                                            pos = Pos2::new(pos.x + offset_colors + 2.0 * radius, pos.y);
                                        }
                                    });
                                    ui.add_space(offset / 4.0);
                                    ui.horizontal(|ui| {
                                        let mut color = state.button_color;
                                        let mut color_text = state.text_color_unselected;
                                        if state.is_rectangle {
                                            color = state.button_color_selected;
                                            color_text = Color32::WHITE;
                                        }
                                        let rect_text = RichText::new("Rectangle")
                                            .color(color_text);
                                        let rectangle_button = egui::Button::new(rect_text)
                                            .fill(color)
                                            .rounding(self.rounding);
                                        if ui.add(rectangle_button).clicked() {
                                            state.current_shape = Some(Shape::Rectangle(
                                                Rect::NOTHING,
                                                state.current_shape_color));
                                            state.is_rectangle = !state.is_rectangle;
                                            state.is_arrow = false;
                                            state.delete_selected_draw = false;
                                        }
                                        color = state.button_color;
                                        color_text = state.text_color_unselected;
                                        if state.is_arrow {
                                            color = state.button_color_selected;
                                            color_text = Color32::WHITE;
                                        }
                                        let arrow_text = RichText::new("Arrow")
                                            .color(color_text);
                                        let arrow_button = egui::Button::new(arrow_text)
                                            .fill(color)
                                            .rounding(self.rounding);
                                        if ui.add(arrow_button).clicked() {
                                            state.current_shape = Some(Shape::Arrow(
                                                Pos2::ZERO,
                                                Pos2::ZERO,
                                                state.current_shape_color));
                                            state.is_arrow = !state.is_arrow;
                                            state.is_rectangle = false;
                                            state.delete_selected_draw = false;
                                        }
                                        color = state.button_color;
                                        color_text = state.text_color_unselected;
                                        if state.delete_selected_draw {
                                            color = Color32::RED;
                                            color_text = Color32::WHITE;
                                        }
                                        let delete_text = RichText::new("Delete Selected")
                                            .color(color_text);
                                        let delete_button = egui::Button::new(delete_text)
                                            .fill(color)
                                            .rounding(self.rounding);
                                        if ui.add(delete_button).clicked() {

                                            state.delete_selected_draw = !state.delete_selected_draw;
                                            state.current_shape = None;
                                            state.is_rectangle = false;
                                            state.is_arrow = false;
                                        }
                                    });
                                });
                            });
                    }
                }
                Some(Mode::Receiver) => {
                    let offset = ctx.screen_rect().height()/15.0;

                    let window = egui::CentralPanel::default()
                        .frame(Frame::default()
                            .fill(Color32::BLACK)
                            .rounding(0.0)
                            .inner_margin(0.0));
                    window.show(ctx, |ui| {
                        match state.received_frames.last() {
                            Some(texture_handle) => {
                                let scaled_size = ctx.screen_rect().size() - Vec2::new(0.0,offset);
                                ui.with_layout(Layout::centered_and_justified(Direction::LeftToRight), |ui| {
                                    ui.add(Image::new(texture_handle)
                                        .max_size(texture_handle.size_vec2())
                                        .fit_to_exact_size(scaled_size));
                                });
                            },
                            None => {
                                ui.with_layout(Layout::centered_and_justified(Direction::LeftToRight), |ui| {
                                    let text = if state.end_send || END_RECEIVE_STATE.load(Ordering::Relaxed) {
                                        "Casting Terminated"
                                    } else if state.pause_receiver {
                                        "Pause casting"
                                    } else if !state.connection {
                                        &format!("No connection to {}", state.address).to_string()
                                    }
                                    else {
                                        "No frame received"
                                    };
                                    let text = RichText::new(text)
                                        .color(Color32::WHITE)
                                        .size(offset)
                                        .strong();
                                    ui.label(text);
                                });
                            }
                        };
                    });

                    let text = RichText::new("Toolbar")
                        .color(state.text_color_unselected);

                    let toolbar = egui::Window::new(text)
                        .max_height(offset)
                        .max_width(offset*2.0)
                        .frame(Frame::default()
                            .fill(state.bg_color)
                            .inner_margin(offset/10.0)
                            .stroke(Stroke::new(1.0, Color32::DARK_GRAY))
                            .rounding(self.rounding))
                        .pivot(Align2::CENTER_BOTTOM)
                        .auto_sized();

                    toolbar.show(ctx, |ui| {
                        self.receive_view(ui, state);
                    });
                }
                Some(Mode::MonitorLost) => {
                    let offset = ctx.screen_rect().height()/15.0;
                    let mut send_state = SEND_STATE.lock().unwrap();
                    send_state.is_paused = true;
                    drop(send_state);
                    let toolbar = egui::CentralPanel::default()
                        .frame(Frame::default()
                            .fill(state.bg_color)
                            .inner_margin(offset/10.0)
                            .stroke(Stroke::new(1.0, Color32::DARK_GRAY))
                            .rounding(self.rounding));
                    let text = "Error \n".to_owned() + "Monitor " + &*state.old_monitor.unwrap().to_string() + " lost";
                    let title_text = RichText::new(text)
                        .color(state.text_color_unselected)
                        .size(offset)
                        .strong();

                    let start_text = RichText::new("Resume Casting")
                        .size(offset)
                        .color(state.text_color);
                    let start_button = egui::Button::new(start_text)
                        .fill(state.button_color_selected)
                        .rounding(self.rounding);

                    let cancel_text = RichText::new("Exit")
                        .color(Color32::WHITE)
                        .size(offset*0.80);
                    let cancel_button = egui::Button::new(cancel_text)
                        .fill(Color32::RED)
                        .rounding(self.rounding);
                    toolbar.show(ctx, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(offset/2.0);
                            ui.label(title_text); //Page Title
                            ui.add_space(offset);
                            ui.label("Select a New Monitor or Exit ");
                            ui.add_space(offset);
                            ScrollArea::horizontal()
                                .animated(true)
                                .drag_to_scroll(true)
                                .enable_scrolling(true)
                                .hscroll(true)
                                .vscroll(false)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add_space(offset);
                                        let monitors = Display::all().unwrap();
                                        for i in 0..monitors.len() {
                                            ui.add_space(offset/2.0);
                                            let text = "Monitor ".to_string() + &*(i + 1).to_string();
                                            let mut color = state.button_color;
                                            let mut text_color = state.text_color_unselected;
                                            if state.monitor.is_some() && i == state.monitor.unwrap().2 {
                                                color = state.button_color_selected;
                                                text_color = state.text_color;
                                            }
                                            let text = RichText::new(text)
                                                .size(offset*0.7)
                                                .color(text_color);
                                            let button = egui::Button::new(text)
                                                .fill(color)
                                                .rounding(self.rounding)
                                                .stroke(Stroke::new(1.0, Color32::GRAY));
                                            if ui.add(button).clicked() {
                                                state.monitor = Some((monitors[i].width() as f32,
                                                                monitors[i].height() as f32,
                                                                i));
                                            };
                                        }
                                    });
                                }); // Monitors Button
                            ui.add_space(offset);
                            if state.monitor.is_some(){
                                if ui.add(start_button).clicked() {
                                    state.mode = Some(Mode::Sender);
                                    let monitor_change = &*MONITOR_CHANGE;
                                    monitor_change.0.store(true, Ordering::Relaxed);
                                    monitor_change.1.store(state.monitor.unwrap().2, Ordering::Relaxed);
                                }
                            }
                            ui.add_space(offset);
                            if ui.add(cancel_button).clicked() {
                                state.reset();
                                END_SEND_STATE.store(true,Ordering::Relaxed);
                            }
                        });
                    });
                }
                }
            if let input = ctx.input(| i| i.clone()) {
                Self::ui_with_hotkeys(self,&input, state);
            }
        }
        fn draw_mode(&self, ctx: &Context, frame_size: Vec2, state: &mut AppState, offset: f32) {
            egui::Area::new("drawing_area".into())
                .fixed_pos(Pos2::new(0.0, 0.0))
                .default_size(Vec2::new(ctx.screen_rect().width(), ctx.screen_rect().height() - offset))
                .order(Order::Background) // Draw on the background layer
                .show(ctx, |ui| {
                    let (response, painter) = ui.allocate_painter(frame_size, Sense::click_and_drag());

                    // Handle shape creation and manipulation
                    if response.drag_started() {
                        let start_pos = response.interact_pointer_pos().unwrap();
                        state.start_pos_draw = Some(start_pos);
                        state.selected_shape_index = None;
                    }
                    else if response.dragged() {
                        let end_pos = response.interact_pointer_pos().unwrap();
                        if state.current_shape.is_some() {
                            let current_shape = state.current_shape.clone().unwrap();
                            match current_shape {
                                Shape::Rectangle(_,_) => {
                                    state.current_shape = Some(Shape::Rectangle(
                                        Rect::from_two_pos(state.start_pos_draw.unwrap(), end_pos),
                                        state.current_shape_color,
                                    ))
                                }
                                Shape::Arrow(_,_,_) => {
                                    state.current_shape = Some(Shape::Arrow(
                                        state.start_pos_draw.unwrap(),
                                        end_pos,
                                        state.current_shape_color,
                                    ))
                                }
                            }
                        }
                    }
                    else if response.drag_stopped() {
                        if state.current_shape.is_some() {
                            state.shapes.push(state.current_shape.clone().unwrap());
                        }
                        state.start_pos_draw = None;
                        state.selected_shape_index = None;
                    }
                    else if response.clicked(){
                        let click_pos = response.interact_pointer_pos().unwrap();
                        state.selected_shape_index = state.shapes.iter().position(|shape| shape_contains_point(shape, click_pos));
                        if let Some(index) = state.selected_shape_index.take() {
                            state.shapes.remove(index);
                        }
                        state.selected_shape_index = None;
                    }
                    // Draw all shapes
                    for (index, shape) in state.shapes.iter().enumerate() {
                        let is_selected = Some(index) == state.selected_shape_index;
                        draw_shape(&painter, shape, is_selected);
                    }

                    // Draw current shape being created
                    if let Some(shape) = &state.current_shape {
                        draw_shape(&painter, shape, true);
                    }
                });
        }
        fn start_recording(state: &mut AppState, width: u32, height: u32) {
            // Ottieni la directory dell'utente (scrivania)
            let filename = Local::now().format("rec_%d-%m-%Y_%H-%M-%S.mp4").to_string();
            let output_file = if let Some(user_dirs) = UserDirs::new() {
                let desktop_path = user_dirs.desktop_dir();
                if let Some(desktop) = desktop_path {
                    let file_path = desktop.join(filename);

                    println!("File salvato su: {}", file_path.display());
                    &*file_path.to_str().unwrap().to_string()
                } else {
                    eprintln!("No desktop directory found");
                    filename.as_str()
                }
            } else {
                eprintln!("No user home directory found");
                filename.as_str()
            };
            //let output_file = "output.mp4"; // Change to desired file path
            let adjusted_width = width & !1; // Round down to the nearest even number
            let adjusted_height = height & !1;
            /*let ffmpeg_command = format!(
                "ffmpeg -f rawvideo -pixel_format rgba -video_size {}x{} -framerate 5 -i pipe:0 -c:v libx264 -preset ultrafast -pix_fmt yuv420p -y {}",
                adjusted_width, adjusted_height, output_file
            );*/

            let child = Command::new("ffmpeg")
                .arg("-f")
                .arg("rawvideo")
                .arg("-pixel_format")
                .arg("rgba")
                .arg("-video_size")
                .arg(format!("{}x{}", adjusted_width, adjusted_height))
                .arg("-framerate")
                .arg("5")
                .arg("-i")
                .arg("pipe:0")
                .arg("-c:v")
                .arg("libx264")
                .arg("-preset")
                .arg("ultrafast")
                .arg("-pix_fmt")
                .arg("yuv420p")
                .arg("-y")
                .arg(output_file)
                .stdin(Stdio::piped())
                .spawn()
                .expect("Failed to start FFmpeg process");


            state.recording_process = Some(child);
            state.is_recording = true;
            println!("Recording started at 5 FPS.");
        }
        fn stop_recording(state: &mut AppState) {
            if let Some(mut process) = state.recording_process.take() {
                // Close stdin if it exists
                if let Some(stdin) = process.stdin.take() {
                    drop(stdin); // Dropping signals EOF to FFmpeg
                }

                // Wait for the process to complete
                if let Err(e) = process.wait() {
                    eprintln!("Failed to wait for FFmpeg process: {}", e);
                }
            }

            state.is_recording = false; // Update the recording state
            println!("Recording stopped.");
        }
        fn ui_with_hotkeys(&self, input: &InputState, state: &mut AppState) {
            match state.mode {
                None => {}
                Some(Mode::Sender) => {
                    if input.modifiers.ctrl && input.key_pressed(Key::B) {
                        let mut send_state = SEND_STATE.lock()
                            .expect("Failed to lock sEND_SEND_STATE");
                        send_state.is_blank_screen = !send_state.is_blank_screen;
                        drop(send_state);
                    }
                    if input.modifiers.ctrl && input.key_pressed(Key::P) {
                        let mut send_state = SEND_STATE.lock()
                            .expect("Failed to lock sEND_SEND_STATE");
                        send_state.is_paused = !send_state.is_paused;
                        send_state.is_blank_screen = false;
                        let (lock, cvar) = &**PAUSE_STATE;
                        let mut paused = lock.lock().unwrap();
                        *paused = send_state.is_paused;
                        cvar.notify_all();
                        drop(paused);
                        drop(send_state);
                    }
                    if input.modifiers.ctrl && input.key_pressed(Key::D){
                        state.is_drawing_mode = !state.is_drawing_mode;
                        if state.is_selecting_area {
                            state.is_selecting_area = false;
                        }
                    }
                    if input.modifiers.ctrl && input.key_pressed(Key::S){
                        let mut send_state = SEND_STATE.lock()
                            .expect("Failed to lock sEND_SEND_STATE");
                        state.is_drawing_mode = false;
                        if state.selected_area == None && !state.is_sending_select_area {
                            state.is_selecting_area = !state.is_selecting_area;
                        }
                        if state.is_sending_select_area {
                            send_state.selected_area = None;
                            state.is_sending_select_area = false;
                            state.selected_area = None;
                            state.start_pos = None;
                        }
                        drop(send_state);
                    }
                }
                Some(Mode::Receiver) => {
                    if input.modifiers.ctrl && input.key_pressed(Key::R){
                        if state.is_recording {
                            MyApp::stop_recording(state);
                        } else {
                            if let Some(texture) = state.received_frames.last() {
                                let dimensions = texture.size_vec2(); // Retrieves dimensions as Vec2 (f32, f32)
                                MyApp::start_recording(state, dimensions.x as u32, dimensions.y as u32);
                            }
                        }
                    }
                }
                Some(Mode::MonitorLost) => {}
            }
            if input.modifiers.ctrl && input.key_pressed(Key::Q) {
                state.is_main_view = true;
                if state.is_sender_view {
                    state.is_sender_view = false;
                    state.is_drawing_mode = false;
                }
                if state.is_receiver_view {
                    state.is_receiver_view = false;
                }
                state.mode = None;
            }

        }
        fn circular_button(ui: &mut Ui, position: Pos2, radius: f32, color32: Color32, text: String) -> Response {
            let size = Vec2::new(radius * 2.0, radius * 2.0);
            let rect = Rect::from_center_size(position, size);

            let response = ui.allocate_rect(rect, Sense::click());

            if ui.is_rect_visible(rect) {
                ui.painter().circle_filled(rect.center(), radius, color32);

                let x_font = FontId::proportional(radius * 0.9);
                let text_color = Color32::WHITE;
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, x_font, text_color);
            }
            response
        }
    }
}