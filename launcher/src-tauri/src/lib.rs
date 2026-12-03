mod input;
mod library;
mod power;
mod sfo;
mod system;
mod vulkan;

pub fn run() {
    tauri::Builder::default()
        .manage(input::Controllers::default())
        .register_asynchronous_uri_scheme_protocol(library::SCHEME, |_ctx, request, responder| {
            // File reads stay off the main thread.
            std::thread::spawn(move || responder.respond(library::serve_image(&request)));
        })
        .setup(|app| {
            input::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            library::games,
            power::power,
            system::system_info,
            system::status,
            vulkan::vulkan_info
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the launcher");
}
