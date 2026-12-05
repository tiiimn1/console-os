mod game;
mod graphics;
mod import;
mod input;
mod library;
mod logs;
mod postrun;
mod power;
mod settings;
mod sfo;
mod system;
mod usb;
mod vulkan;

pub fn run() {
    tauri::Builder::default()
        .manage(input::Controllers::default())
        .manage(usb::Drives::default())
        .manage(game::Games::default())
        .manage(import::Importer::default())
        .register_asynchronous_uri_scheme_protocol(library::SCHEME, |_ctx, request, responder| {
            // File reads stay off the main thread.
            std::thread::spawn(move || responder.respond(library::serve_image(&request)));
        })
        .setup(|app| {
            input::spawn(app.handle().clone());
            usb::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            game::launch_game,
            import::import_game,
            import::cancel_import,
            library::games,
            logs::export_logs,
            power::power,
            settings::set_game_gpu,
            system::system_info,
            system::status,
            usb::usb_drives,
            vulkan::vulkan_info
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the launcher");
}
