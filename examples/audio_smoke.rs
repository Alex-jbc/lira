//! Verificación de humo del motor de audio, sin interfaz gráfica.
//!
//! Uso: `cargo run --example audio_smoke -- /ruta/archivo.mp3 [segundos]`
//!
//! Reproduce el archivo, informa posición/duración, prueba un seek y un cambio
//! de volumen, y termina con código 0 solo si la posición avanzó.

use std::path::PathBuf;
use std::time::Duration;

use glib::ControlFlow;
use lira::app::state::PlayerModel;
use lira::audio::AudioEngine;
use lira::library::model::Track;
use lira::settings::Settings;

fn main() -> glib::ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1).map(PathBuf::from) else {
        eprintln!("uso: audio_smoke <archivo-de-audio> [segundos]");
        return glib::ExitCode::FAILURE;
    };
    let seconds: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(8);

    let model = PlayerModel::from_settings(&Settings::default());
    let engine = AudioEngine::new(model.clone());

    let path = std::path::absolute(&path).expect("ruta de audio no válida");
    let track = Track::from_path(&path);
    model.set_queue(vec![track.clone()], 0);
    if let Err(err) = engine.play_track(&track) {
        eprintln!("ERROR: {err}");
        return glib::ExitCode::FAILURE;
    }

    let loop_ = glib::MainLoop::new(None, false);
    let loop_for_tick = loop_.clone();

    let model_tick = model.clone();
    let engine_tick = engine.clone();
    let started = std::time::Instant::now();
    let mut sought = false;
    glib::timeout_add_local(Duration::from_millis(500), move || {
        let data = model_tick.snapshot();
        println!(
            "t={:.1}s estado={} posición={:.2} duración={:?} volumen={:.2} error={:?}",
            started.elapsed().as_secs_f64(),
            if data.playing {
                "reproduciendo"
            } else {
                "detenido"
            },
            data.position,
            data.duration,
            data.volume,
            data.error
        );

        if !sought && data.position > 0.5 {
            sought = true;
            engine_tick.seek(1.5);
            engine_tick.set_volume(0.5);
            println!("-- seek a 1.5 s y volumen 0.5 --");
        }

        if started.elapsed() >= Duration::from_secs(seconds) {
            loop_quit(&loop_for_tick);
            return ControlFlow::Break;
        }
        ControlFlow::Continue
    });

    loop_.run();

    let position = model.position();
    let error = model.snapshot().error.clone();
    engine.stop();
    if position > 0.0 && error.is_none() {
        println!("OK: reproducción verificada (posición {position:.2} s)");
        glib::ExitCode::SUCCESS
    } else {
        eprintln!("FALLO: no se reprodujo audio ({error:?})");
        glib::ExitCode::FAILURE
    }
}

fn loop_quit(loop_: &glib::MainLoop) {
    if loop_.is_running() {
        loop_.quit();
    }
}
