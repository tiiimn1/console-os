mod input;
mod power;
mod sfo;
mod system;
mod vulkan;

pub fn run() {
    tauri::Builder::default()
        .manage(input::Controllers::default())
        .setup(|app| {
            input::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            power::power,
            system::system_info,
            system::status,
            vulkan::vulkan_info
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the launcher");
}
