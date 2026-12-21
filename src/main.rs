mod demo;
mod export;
mod history;
mod import;
mod model;
mod photos;
mod saver;
mod store;
mod text;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    // L'AppImage peut fournir des bibliothèques de secours. Elles sont pour nous seuls : les
    // transmettre ferait échouer les programmes du système que nous lançons (zenity).
    if let Some(before) = std::env::var_os("REPARTITION_LD_AVANT") {
        // SAFETY : aucun autre fil d'exécution n'existe encore.
        unsafe {
            if before.is_empty() { std::env::remove_var("LD_LIBRARY_PATH") } else { std::env::set_var("LD_LIBRARY_PATH", before) }
            std::env::remove_var("REPARTITION_LD_AVANT");
        }
    }
    let arg = std::env::args_os().nth(1).map(Into::into);
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/repartition.png")).unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Répartition des classes")
            .with_app_id("repartition")
            .with_icon(icon)
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([820.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native("repartition", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc, arg)))))
}
