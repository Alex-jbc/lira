# Arquitectura de Lira

## Principios

1. La interfaz no contiene lógica de audio, red ni IO pesado.
2. La lógica verificable (cola, LRC, preferencias) no depende de GTK.
3. Un único estado de reproducción (`PlayerModel`) alimenta la interfaz y,
   en Linux, MPRIS.
4. Todo lo lento (escaneo, metadatos, carátulas, LRCLIB) ocurre fuera del hilo
   principal y se comunica por eventos.

## Módulos

| Módulo | Responsabilidad | Depende de GTK |
|---|---|---|
| `app::application` | Ciclo de vida, acciones (`app.*`, `win.*`), selectores, escaneo | Sí |
| `app::state` | `PlayerModel` observable: estado único de reproducción | No |
| `audio::engine` | `playbin3`, transporte, seek, volumen, EOS/errores | No (GStreamer) |
| `audio` (raíz) | Errores tipados y traducción de errores de GStreamer | No |
| `library::model` | `Track` y utilidades de presentación | No |
| `library::db` | Esquema SQLite, carga, upsert incremental y favoritos | No |
| `library::scanner` | Recorrido de carpetas, metadatos `lofty` y carátulas | No |
| `playlist::queue` | Cola, orden, aleatorio, repetición e historial | No |
| `lyrics::lrc` | Parser LRC, offsets y línea activa | No |
| `lyrics::store` | Orden local → caché → LRCLIB y caché en disco | No |
| `lyrics::lrclib` | Cliente HTTP de LRCLIB con búsqueda de respaldo | No (libsoup) |
| `settings` | Estructura y saneado de preferencias | No |
| `settings::store` | JSON atómico + guardado diferido | GLib |
| `mpris` | Interfaz `org.mpris.MediaPlayer2.lira` por D-Bus, solo en Linux | Sí (ventana y GIO) |
| `ui::window` | Composición principal, capturas, modo zen y atajos | Sí |
| `ui::now_playing` | Portada, título, artista/álbum, acciones | Sí |
| `ui::rotating_cover` | Portada circular Cairo sin aro (20 fps, 46–300 px) | Sí |
| `ui::cover_cell` | Miniaturas de filas con Cairo | Sí |
| `ui::panel` | Pestañas Cola / Letras / Relacionado / Info y búsqueda | Sí |
| `ui::lyrics_view` | Carga diferida, resaltado y scroll; estilos de panel y pantalla completa | Sí |
| `ui::zen` | Vista compacta (arrastrable y translúcida) y letras a pantalla completa | Sí |
| `ui::widget` | Ventana de 400×112 con portada, progreso y controles | Sí |
| `ui::player_bar` | Progreso, transporte, volumen y pista actual | Sí |
| `ui::theme` | CSS, esquema de color y acento dinámico | Sí |
| `utils` | Rutas XDG en Linux o LocalAppData en Windows, formato de tiempo, RNG determinista | No |

## Diferencias entre plataformas

En Linux la aplicación registra MPRIS y notificaciones de escritorio al crear
la ventana. Windows usa el mismo modelo, los mismos controles de reproducción
y el selector de archivos con filtro por extensión.

En Windows x64, `build.rs` incorpora el icono con `windres`. Cuando detecta
la carpeta de complementos del paquete, `main` configura GStreamer antes de
crear hilos. El script de empaquetado resuelve las DLL del ejecutable y de los
complementos cargados en tiempo de ejecución. El widget de Windows usa
`SetWindowPos` al mostrarse para conservar el orden de las ventanas sin
sondear el foco. Desactiva la animación de la portada y cambia el intervalo
del temporizador de posición de 250 a 1000 ms hasta que se oculta.
Las instrucciones de compilación
están en [WINDOWS.md](WINDOWS.md).

## Flujo de datos

```
GStreamer (bus + polling 250 ms) ──► PlayerModel ──► suscriptores UI / MPRIS
        ▲                                 │
        │                                 └──► persistencia (cola, volumen, …)
        └── comandos (play, seek, volumen) desde UI / acciones / MPRIS
```

- `PlayerModel::update` aplica un cambio y notifica a todos los suscriptores
  (estado completo).
- `PlayerModel::update_position` solo notifica a los suscriptores de posición
  (4 Hz), evitando reconstruir listas o etiquetas ajenas al progreso.
- `refresh_queue_metadata` completa las pistas restauradas desde JSON cuando
  termina de cargar la biblioteca; los suscriptores comparan huellas para
  reconstruir solo lo necesario.
- Regla: ningún suscriptor muta el modelo (evita préstamos reentrantes).

## Hilos y bloqueos

- Hilo principal: GTK, `PlayerModel`, bus watch de GStreamer (`add_watch_local`)
  y polling de posición (`timeout_add_local`).
- Biblioteca: el escaneo corre en un `std::thread` con su propia conexión
  SQLite; el resultado se recoge con `glib::timeout_add_local` cada 200 ms.
  Al terminar se actualiza `PlayerModel.library` en el hilo principal. Un
  temporizador de 30 s lanza el mismo escaneo incremental mientras la app está
  abierta (vigilancia de archivos nuevos).
- Apertura de carpeta: la lista recursiva y la lectura de metadatos se hacen en
  un `std::thread`; la cola se actualiza en el hilo principal al terminar.
- Letras: la red usa libsoup sobre el bucle GLib. La vista de letras se crea
  siempre, pero solo carga texto cuando su pestaña está mapeada.
- MPRIS: hilo dedicado con `zbus` y canal al hilo principal.

## Persistencia

- Preferencias: `$XDG_CONFIG_HOME/lira/settings.json`
  - escritura atómica (`*.tmp` + `rename`), guardado agrupado a 600 ms.
  - archivo corrupto → `.bak` + valores por defecto.
  - incluye volumen, tema, carpetas, orden, cola y geometría de ventana.
- Biblioteca: `$XDG_DATA_HOME/lira/library.db` (SQLite; tabla `tracks` con
  ruta única, metadatos, carátula y sello `mtime`/`size` para el incremental).
- Caché de letras: `$XDG_DATA_HOME/lira/lyrics/` (nombre estable a partir de
  artista, título y álbum).
- Carátulas: `$XDG_CACHE_HOME/lira/covers/` (nombre derivado del hash del
  contenido, para compartir portada entre pistas del mismo álbum).

## Decisiones y alternativas descartadas

| Decisión | Motivo | Alternativa descartada |
|---|---|---|
| `playbin3` directo | Control explícito de EOS, seek y volumen; menos capas | `gstreamer-play` |
| Metadatos con `lofty` | Lectura síncrona barata en el escáner; sin pipelines por archivo | `gst-discoverer` |
| SQLite para la biblioteca | Consultas, orden, búsqueda e incremental con RAM acotada | JSON único en memoria |
| JSON para preferencias | Pocas claves, sin esquemas que instalar en desarrollo | GSettings |
| libsoup3 para LRCLIB | Ya presente en el runtime GNOME; sin runtime async extra | `reqwest`/tokio |
| `PlayerModel` propio | Simple, sin dependencias reactivas y suficiente para 4 Hz | frameworks reactivos |
| RNG xorshift propio | Una sola necesidad (barajar); pruebas deterministas | crate `rand` |
| Cairo para portadas | Evita el coste de `gdk-pixbuf`/Glycin y mantiene el PSS bajo | texturas GL |
| Escaneo al arrancar | Los archivos nuevos aparecen sin exigir F5 | escaneo solo manual |
| Vigilancia cada 30 s | Detecta una descarga sin reabrir la carpeta; el incremental la hace barata | `GFileMonitor` por carpeta |
| Portada sin aro | El aro competía con la carátula y no aportaba información; el círculo limpio ocupa todo el radio | aro de acento dibujado en Cairo (retirado) |
| Ventana zen arrastrable con `GtkWindowHandle` | Permite mover una ventana sin decoración sin añadir una barra de arrastre | barra de título propia |
| Letras a pantalla completa | Es el contenido que se mira en ese modo; la portada grande no aportaba nada a pantalla completa | mantener la portada y un panel de letras lateral |
| Línea activa blanca en pantalla completa | El acento de la carátula se queda corto de contraste en texto grande sobre fondo oscuro | acento de la portada |
| Widget con salida en la esquina y controles centrados | La fila de controles dejaba un hueco grande a la derecha y el conjunto se veía desequilibrado | alargar la barra o añadir más controles |
| Widget como segunda ventana | Sustituye a la principal y reutiliza `RotatingCover`, `PlayerModel` y el motor | panel flotante dentro de la ventana normal |
| Transparencia con clase CSS + `alpha()` | Se activa y desactiva en vivo, sin recrear ventanas, y el CSS del tema sigue mandando | ventana con `GdkSurface` propia |
| Sin «siempre encima» ni posición recordada | Wayland no posiciona toplevels y `gtk4-layer-shell` no es dependencia | capa de compositor externa |
| Ecualizador descartado | Se probó una animación sintética; se retiró por decisión del usuario | analizar el espectro real de GStreamer |

## Comportamiento de biblioteca

- Al arrancar se carga la caché SQLite y después se lanza un escaneo
  incremental en segundo plano. La UI se actualiza aunque el número de pistas
  no cambie (huella de metadatos).
- «Añadir carpeta» incorpora la carpeta y reescanea; «Abrir carpeta» encola
  todas las pistas compatibles, reproduce la primera y también la añade a la
  biblioteca para conservar metadatos tras reiniciar.
- «Abrir archivos» y los argumentos CLI reutilizan metadatos de la biblioteca o
  los leen con `lofty` si el archivo está fuera de ella.
- La pestaña Relacionado muestra la biblioteca completa; la búsqueda filtra
  toda la biblioteca y el desplegable ordena por artista, título, álbum o
  duración.
- Si la cola está vacía al terminar un escaneo manual, se rellena con la
  biblioteca. La vigilancia periódica no rellena colas vacías: solo añade al
  final las pistas que no estaban en la biblioteca anterior, sin tocar la pista
  actual ni la reproducción.

## Modos de ventana

`ZenMode` (`Off`, `Window`, `Fullscreen`) y el modo widget comparten la misma
ventana principal o la sustituyen:

- **Off**: ventana normal con decoración del tema y fondo opaco.
- **Window**: la ventana pierde la decoración (`set_decorated(false)`), se
  fija a 420×600 y la página zen se envuelve en `GtkWindowHandle` para
  arrastrarla. Con transparencia activa se añade la clase `glass` a la ventana
  (fondo transparente) y la tarjeta `.zen.translucent-card` pinta su propio
  fondo `alpha(@window_bg_color, 0.82)`, radio y sombra, con 10 px de margen
  para que se vea la sombra. Sin transparencia, el margen es 0 y el fondo es
  opaco.
- **Fullscreen**: la página zen ocupa todo, sin margen, radio ni transparencia.
  Muestra una segunda página con las letras grandes y centradas (línea activa
  en blanco, resto atenuado, desplazamiento animado) y una barra inferior con
  portada, título, transporte y progreso. Las líneas se cargan al mostrarse la
  página y el reproductor comparte el mismo `PlayerModel` que el panel.
- **Widget**: se oculta la ventana principal y se crea una `gtk::Window` de
  400×112 sin decoración con `GtkWindowHandle`, la clase `widget-window`
  (fondo transparente) y una tarjeta `.widget-card`. Al salir se destruye la
  ventana del widget y se vuelve a presentar la principal. El `refresh_frame`
  centraliza la aplicación del marco al cambiar de modo o de preferencia.

La transparencia se guarda como `translucent` (activa por defecto) y se aplica
en vivo a la vista zen y al widget.

## Deuda conocida / límites

- El objetivo de ≤50 MB de PSS no se cumple en la medición actual (53–60 MB);
  se documenta el valor real en `docs/TESTING.md`.
- El widget y el zen de ventana no se quedan siempre encima ni recuerdan su
  posición entre sesiones.
- El escáner ignora enlaces simbólicos y carpetas ocultas.
- La integración Flatpak usa el portal del escritorio; las carpetas fuera de
  `xdg-music` pueden requerir permisos adicionales del portal.
