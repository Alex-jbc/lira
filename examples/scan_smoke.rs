//! Verificación headless del escáner: indexa carpetas en una base temporal y
//! muestra los metadatos y carátulas encontrados.
//!
//! Uso: cargo run --example scan_smoke -- <carpeta> [carpeta…]

use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    env_logger::init();
    let folders: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if folders.is_empty() {
        eprintln!("Uso: scan_smoke <carpeta> [carpeta…]");
        std::process::exit(2);
    }

    let db_path = std::env::var_os("LIRA_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("lira-scan-smoke.db"));

    let summary = lira::library::scanner::scan(&db_path, &folders)?;
    println!(
        "BD: {}\nPistas: {}\n+{} nuevas, {} actualizadas, {} eliminadas, {} omitidas",
        db_path.display(),
        summary.tracks.len(),
        summary.added,
        summary.updated,
        summary.removed,
        summary.skipped
    );
    for track in &summary.tracks {
        println!(
            "  [{}] {} | {} | {} | {} | {}",
            track.id,
            track.title,
            track.artist_or_default(),
            track.album_or_default(),
            track
                .duration
                .map(|d| format!("{:.1}s", d.as_secs_f64()))
                .unwrap_or_else(|| "—".into()),
            track
                .cover_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "sin carátula".into())
        );
    }
    Ok(())
}
