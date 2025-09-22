pub mod app_state{
    use crate::general::{Mode, Shape};
    use eframe::epaint::Color32;
    use egui::Pos2;
    use egui::Rect;
    use egui::TextureHandle;
    use std::fmt::{Display, Formatter};
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    pub struct AppState {
        pub address: String,
        pub port: u16,
        pub mode: Option<Mode>,           // Ensure `Mode` is defined in your project
        pub received_frames: Vec<TextureHandle>,
        pub new_frame_received: Arc<AtomicBool>,
        pub end_send: bool,
        pub pause_receiver: bool,
        pub connection: bool,
        // Area selection
        pub is_sending_select_area: bool,              // Flag to indicate if area selection is in progress
        pub is_selecting_area: bool,
        pub start_pos: Option<Pos2>,           // Starting position of the selection
        pub selected_area: Option<Rect>,       // Selected screen area

        //UI View
        pub is_main_view: bool,
        pub is_sender_view: bool,
        pub is_receiver_view: bool,
        pub text_color: Color32,
        pub text_color_unselected: Color32,
        pub button_color: Color32,
        pub button_color_selected: Color32,
        pub bg_color: Color32,

        // To draw
        pub is_drawing_mode: bool,
        pub start_pos_draw: Option<Pos2>,
        pub shapes: Vec<Shape>,
        pub current_shape: Option<Shape>,
        pub selected_shape_index: Option<usize>,
        pub is_rectangle: bool,
        pub is_arrow: bool,
        pub delete_selected_draw: bool,
        pub current_shape_color : Color32,
        
        //Monitor
        pub monitor: Option<(f32,f32,usize)>, //Contains the screen dimension and the id of the display used
        pub old_monitor: Option<usize>,
        //to record
        pub is_recording: bool,
        pub recording_process: Option<std::process::Child>,
        pub frame_count: usize,
        
        //To Exit
        pub is_exiting: bool,
    }

    pub struct SendState {
        pub is_paused: bool,
        pub is_blank_screen: bool,
        pub selected_area: Option<Rect>,
        pub frame: Option<(Vec<u8>,usize,usize)>,
        pub is_selecting_area: bool,
    }
    
    impl Default for SendState{
        fn default() -> Self {
            SendState{
                is_paused: false,
                is_blank_screen: false,
                selected_area: None,
                frame: None,
                is_selecting_area: false,
            }
        }
    }

    impl std::fmt::Debug for AppState {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("AppState")
                .field("address", &self.address)
                .field("port", &self.port)
                .field("mode", &self.mode)
                .field("received_frames", &self.received_frames.len()) // Display length of received_frames
                .field("new_frame_received", &self.new_frame_received.load(Ordering::SeqCst))
                .field("selecting_area", &self.is_sending_select_area)
                .field("start_pos", &self.start_pos)
                .field("selected_area", &self.selected_area)
                .finish()
        }
    }

    impl Default for AppState {
        fn default() -> Self {
            AppState {
                address: "127.0.0.1".to_string(),
                port: 8080,
                mode: None,
                received_frames: Vec::new(),
                new_frame_received: Arc::new(AtomicBool::new(false)),
                end_send: false,
                pause_receiver: false,
                connection: false,
                // Default values for area selection
                is_sending_select_area: false,
                start_pos: None,
                selected_area: None,
                is_selecting_area: false,
                
                //Selected monitor
                monitor: None,
                
                is_drawing_mode: false,
                start_pos_draw: None,
                shapes: Vec::new(),
                current_shape: None,
                selected_shape_index: None,
                is_main_view: true,
                is_receiver_view:false,
                is_sender_view: false,
                is_recording: false,
                is_exiting: false,
                is_rectangle: false,
                is_arrow: false,
                recording_process: None,
                frame_count: 0,
                delete_selected_draw: false,
                current_shape_color: Color32::RED,
                text_color_unselected: Color32::GRAY,
                text_color: Color32::from_rgb(39,101,248),
                button_color: Color32::GRAY,
                button_color_selected: Color32::from_rgb(39,101,248),
                bg_color: Color32::WHITE,
                old_monitor: None,
            }
        }
    }
    impl AppState {
        pub fn reset(&mut self) {
            self.old_monitor = None;
            self.monitor = None;
            self.received_frames = Vec::new();
            self.new_frame_received = Arc::new(AtomicBool::new(false));
            self.is_drawing_mode = false;
            self.mode = None;
            self.is_main_view = true;
            self.is_sender_view = false;
            self.shapes.clear();
            self.is_selecting_area = false;
            self.start_pos = None;
            self.selected_area = None;
            self.current_shape = None;
            self.selected_shape_index = None;
            self.is_rectangle = false;
            self.is_arrow = false;
            self.delete_selected_draw = false;
            self.end_send = false;
            self.pause_receiver = false;
            self.connection = false;
            self.recording_process = None;
            self.is_recording = false;
        }
    }
    impl Display for AppState {
        fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
            let mode = match self.mode {
                Some(mode) => format!("Mode: {:?}", mode),
                None => "None".to_string(),
            };
            let view = if self.is_main_view {
                "Main".to_string()
            } else if self.is_receiver_view {
                "Receiver".to_string()
            } else if self.is_sender_view {
                "Sender".to_string()
            } else {
                "None".to_string()
            };
            let start_pos = if self.start_pos.is_some() {
                format!("{} , {}", self.start_pos.unwrap().x, self.start_pos.unwrap().y)
            } else {
                "None".to_string()
            };

            let monitor = match self.monitor {
                None => {"None".to_string()},
                Some(_) => {format!(" {} | Dim: {}, {}", self.monitor.unwrap().2,self.monitor.unwrap().0, self.monitor.unwrap().1)}
            };
            write!(
                f,
                "AppState: {{
                        address: {}, port: {},
                        mode: {},
                        is_sending_select_area: {},
                        is_selecting_area: {},
                        start_pos: {},
                        selected_area: {:?},
                        View: {},
                        is_drawing_mode: {},
                        shapes: {} shapes,
                        is_rectangle: {},
                        is_arrow: {},
                        delete_selected_draw: {},
                        monitor: {:?},
                        is_recording: {},
                        frame_count: {},
                        is_exiting: {}
                    }}",
                self.address,
                self.port,
                mode,
                self.is_sending_select_area,
                self.is_selecting_area,
                start_pos,
                self.selected_area,
                view,
                self.is_drawing_mode,
                self.shapes.len(),
                self.is_rectangle,
                self.is_arrow,
                self.delete_selected_draw,
                monitor,
                self.is_recording,
                self.frame_count,
                self.is_exiting
            )
        }
    }
}
