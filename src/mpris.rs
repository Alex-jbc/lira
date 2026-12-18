//! Integración MPRIS 2 para controles multimedia y notificaciones del escritorio.
//!
//! Se registra directamente sobre la conexión D-Bus de GIO, en el hilo
//! principal, para poder leer y mutar el modelo sin canales intermedios.

use gio::prelude::*;
use gtk::prelude::*;

use crate::app::state::{PlayerData, PlayerModel};
use crate::audio::AudioEngine;
use crate::library::model::Track;
use crate::playlist::queue::RepeatMode;

const BUS_NAME: &str = "org.mpris.MediaPlayer2.lira";
const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT_IFACE: &str = "org.mpris.MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";

const XML: &str = r#"
<node>
  <interface name="org.mpris.MediaPlayer2">
    <method name="Raise"/>
    <method name="Quit"/>
    <property name="CanQuit" type="b" access="read"/>
    <property name="CanRaise" type="b" access="read"/>
    <property name="HasTrackList" type="b" access="read"/>
    <property name="Identity" type="s" access="read"/>
    <property name="DesktopEntry" type="s" access="read"/>
    <property name="SupportedUriSchemes" type="as" access="read"/>
    <property name="SupportedMimeTypes" type="as" access="read"/>
  </interface>
  <interface name="org.mpris.MediaPlayer2.Player">
    <method name="Next"/>
    <method name="Previous"/>
    <method name="Pause"/>
    <method name="PlayPause"/>
    <method name="Stop"/>
    <method name="Play"/>
    <method name="Seek">
      <arg name="Offset" type="x" direction="in"/>
    </method>
    <method name="SetPosition">
      <arg name="TrackId" type="o" direction="in"/>
      <arg name="Position" type="x" direction="in"/>
    </method>
    <method name="OpenUri">
      <arg name="Uri" type="s" direction="in"/>
    </method>
    <signal name="Seeked">
      <arg name="Position" type="x"/>
    </signal>
    <property name="PlaybackStatus" type="s" access="read"/>
    <property name="LoopStatus" type="s" access="readwrite"/>
    <property name="Rate" type="d" access="readwrite"/>
    <property name="Shuffle" type="b" access="readwrite"/>
    <property name="Metadata" type="a{sv}" access="read"/>
    <property name="Volume" type="d" access="readwrite"/>
    <property name="Position" type="x" access="read"/>
    <property name="MinimumRate" type="d" access="read"/>
    <property name="MaximumRate" type="d" access="read"/>
    <property name="CanGoNext" type="b" access="read"/>
    <property name="CanGoPrevious" type="b" access="read"/>
    <property name="CanPlay" type="b" access="read"/>
    <property name="CanPause" type="b" access="read"/>
    <property name="CanSeek" type="b" access="read"/>
    <property name="CanControl" type="b" access="read"/>
  </interface>
</node>
"#;

pub struct Mpris {
    _connection: gio::DBusConnection,
    _node: gio::DBusNodeInfo,
    _registrations: Vec<gio::RegistrationId>,
}

pub fn start(
    model: &PlayerModel,
    engine: &AudioEngine,
    window: &adw::ApplicationWindow,
) -> Option<Mpris> {
    let connection = match gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
        Ok(connection) => connection,
        Err(err) => {
            log::debug!("MPRIS: no hay bus de sesión: {err}");
            return None;
        }
    };

    let request = connection.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
        Some(&(BUS_NAME, 0u32).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        2_000,
        None::<&gio::Cancellable>,
    );
    if let Err(err) = request {
        log::debug!("MPRIS: no se pudo solicitar {BUS_NAME}: {err}");
        return None;
    }

    let node = match gio::DBusNodeInfo::for_xml(XML) {
        Ok(node) => node,
        Err(err) => {
            log::warn!("MPRIS: XML inválido: {err}");
            return None;
        }
    };
    let root = node.lookup_interface(ROOT_IFACE)?;
    let player = node.lookup_interface(PLAYER_IFACE)?;

    // La ventana se cierra o se presenta desde el bus; se usa una referencia
    // débil para no crear un ciclo con la ventana.
    let window_weak = window.downgrade();
    let root_registration = {
        let window = window_weak.clone();
        connection
            .register_object(PATH, &root)
            .method_call(move |_, _, _, _, method, _, invocation| match method {
                "Raise" => {
                    if let Some(window) = window.upgrade() {
                        window.present();
                    }
                    invocation.return_value(None);
                }
                "Quit" => {
                    if let Some(window) = window.upgrade() {
                        window.close();
                    }
                    invocation.return_value(None);
                }
                _ => invocation.return_dbus_error(
                    "org.freedesktop.DBus.Error.NotSupported",
                    "Método no implementado",
                ),
            })
            .property(move |_, _, _, _, property| match property {
                "CanQuit" | "CanRaise" => true.to_variant(),
                "HasTrackList" => false.to_variant(),
                "Identity" => "Lira".to_variant(),
                "DesktopEntry" => "io.github.xsouls.Lira".to_variant(),
                "SupportedUriSchemes" => vec!["file"].to_variant(),
                "SupportedMimeTypes" => vec![
                    "audio/mpeg",
                    "audio/flac",
                    "audio/ogg",
                    "audio/opus",
                    "audio/mp4",
                    "audio/wav",
                ]
                .to_variant(),
                _ => ().to_variant(),
            })
            .build()
            .ok()?
    };

    let player_registration = {
        let model_method = model.clone();
        let model_property = model.clone();
        let model_setter = model.clone();
        let engine_method = engine.clone();
        let engine_setter = engine.clone();
        let connection_for_seek = connection.clone();
        connection
            .register_object(PATH, &player)
            .method_call(move |_, _, _, _, method, parameters, invocation| {
                match method {
                    "Next" => engine_method.next(),
                    "Previous" => engine_method.previous(),
                    "Play" => engine_method.set_playing(true),
                    "Pause" => engine_method.set_playing(false),
                    "PlayPause" => engine_method.toggle(),
                    "Stop" => engine_method.stop(),
                    "Seek" => {
                        if let Some((offset,)) = parameters.get::<(i64,)>() {
                            let target =
                                (model_method.position() + offset as f64 / 1_000_000.0).max(0.0);
                            engine_method.seek(target);
                            let _ = connection_for_seek.emit_signal(
                                None,
                                PATH,
                                PLAYER_IFACE,
                                "Seeked",
                                Some(&((target * 1_000_000.0).round() as i64).to_variant()),
                            );
                        }
                    }
                    "SetPosition" => {
                        if let Some(position) = parameters.child_value(1).get::<i64>() {
                            engine_method.seek((position as f64 / 1_000_000.0).max(0.0));
                        }
                    }
                    "OpenUri" => {
                        if let Some((uri,)) = parameters.get::<(String,)>()
                            && let Ok((path, _)) = glib::filename_from_uri(&uri)
                        {
                            let track = Track::from_path(&path);
                            model_method.set_queue(vec![track.clone()], 0);
                            let _ = engine_method.play_track(&track);
                        }
                    }
                    _ => {
                        invocation.return_dbus_error(
                            "org.freedesktop.DBus.Error.NotSupported",
                            "Método no implementado",
                        );
                        return;
                    }
                }
                invocation.return_value(None);
            })
            .property(move |_, _, _, _, property| {
                let data = model_property.snapshot();
                player_property(&data, property)
            })
            .set_property(move |_, _, _, _, property, value| match property {
                "Volume" => value.get::<f64>().is_some_and(|volume| {
                    engine_setter.set_volume(volume);
                    true
                }),
                "Shuffle" => value.get::<bool>().is_some_and(|enabled| {
                    model_setter.set_shuffle(enabled);
                    true
                }),
                "LoopStatus" => value.get::<String>().is_some_and(|status| {
                    let mode = match status.as_str() {
                        "Track" => RepeatMode::One,
                        "Playlist" => RepeatMode::All,
                        _ => RepeatMode::Off,
                    };
                    model_setter.set_repeat(mode);
                    true
                }),
                _ => false,
            })
            .build()
            .ok()?
    };

    emit_properties(&connection, model);

    Some(Mpris {
        _connection: connection,
        _node: node,
        _registrations: vec![root_registration, player_registration],
    })
}

fn player_property(data: &PlayerData, property: &str) -> glib::Variant {
    match property {
        "PlaybackStatus" => playback_status(data).to_variant(),
        "LoopStatus" => loop_status(data.queue.repeat()).to_variant(),
        "Rate" => 1.0f64.to_variant(),
        "Shuffle" => data.queue.shuffle().to_variant(),
        "Metadata" => metadata(data),
        "Volume" => data.volume.to_variant(),
        "Position" => ((data.position.max(0.0) * 1_000_000.0).round() as i64).to_variant(),
        "MinimumRate" | "MaximumRate" => 1.0f64.to_variant(),
        "CanGoNext" | "CanGoPrevious" | "CanSeek" | "CanControl" => true.to_variant(),
        "CanPlay" | "CanPause" => data.current().is_some().to_variant(),
        _ => ().to_variant(),
    }
}

fn playback_status(data: &PlayerData) -> &'static str {
    if data.current().is_none() {
        "Stopped"
    } else if data.playing {
        "Playing"
    } else {
        "Paused"
    }
}

fn loop_status(mode: RepeatMode) -> &'static str {
    match mode {
        RepeatMode::Off => "None",
        RepeatMode::One => "Track",
        RepeatMode::All => "Playlist",
    }
}

fn metadata(data: &PlayerData) -> glib::Variant {
    let dict = glib::VariantDict::new(None);
    let Some(track) = data.current() else {
        return dict.end();
    };
    let id = format!("/io/github/xsouls/Lira/track/{}", track.id.max(1));
    if let Ok(path) = glib::variant::ObjectPath::try_from(id) {
        dict.insert("mpris:trackid", path);
    }
    dict.insert("xesam:title", track.title.clone());
    dict.insert("xesam:artist", vec![track.artist_or_default().to_string()]);
    dict.insert("xesam:album", track.album_or_default().to_string());
    if let Some(duration) = track.duration {
        dict.insert("mpris:length", duration.as_micros() as i64);
    }
    if let Some(cover) = &track.cover_path {
        dict.insert("mpris:artUrl", gio::File::for_path(cover).uri().to_string());
    }
    dict.end()
}

fn emit_properties(connection: &gio::DBusConnection, model: &PlayerModel) {
    let connection = connection.clone();
    model.subscribe(move |data| {
        let changed = glib::VariantDict::new(None);
        changed.insert_value("PlaybackStatus", &playback_status(data).to_variant());
        changed.insert_value("LoopStatus", &loop_status(data.queue.repeat()).to_variant());
        changed.insert_value("Shuffle", &data.queue.shuffle().to_variant());
        changed.insert_value("Metadata", &metadata(data));
        changed.insert_value("Volume", &data.volume.to_variant());
        changed.insert_value("CanPlay", &data.current().is_some().to_variant());
        changed.insert_value("CanPause", &data.current().is_some().to_variant());

        let parameters = (PLAYER_IFACE, changed.end(), Vec::<String>::new()).to_variant();
        if let Err(err) = connection.emit_signal(
            None,
            PATH,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            Some(&parameters),
        ) {
            log::debug!("MPRIS: no se pudo emitir PropertiesChanged: {err}");
        }
    });
}
