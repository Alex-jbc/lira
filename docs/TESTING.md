# Pruebas

## Pruebas de Windows

La [guía de Windows](WINDOWS.md) explica cómo probar el escáner y la
reproducción con archivos locales. Después de empaquetar, ejecuta en
PowerShell desde la raíz del proyecto

```powershell
./scripts/test-windows.ps1 -Bundle target/lira-windows-x86_64
./scripts/test-windows.ps1 -Bundle target/lira-windows-x86_64 -Widget
```

La prueba inicia el ejecutable con un perfil temporal y sin MSYS2 en el
`PATH`, verifica SQLite y el registro de GStreamer, guarda una captura y
cierra la ventana. Los resultados quedan en una carpeta `target/smoke-*`.
Con `-Widget` también comprueba el estilo nativo `WS_EX_TOPMOST` antes de
restaurar la ventana principal y confirma que esta última no queda fijada.

En una prueba local de Windows x64 pasaron 76 pruebas de Rust. El widget en
reposo tras reproducir un WAV de seis segundos promedió un 0,16 % de un
núcleo durante diez segundos, con 93,1 MiB de memoria de trabajo al final.
Son datos del proceso completo en una compilación de desarrollo con el
ejecutable sin símbolos. No son equivalentes a las medidas PSS de Fedora.

## Pruebas originales en Fedora (sin interfaz ni audio)

```bash
cargo test
cargo clippy --all-targets
cargo fmt -- --check
```

Resultado medido en esta iteración: **74 superadas, 0 fallidas**, `clippy` sin
avisos y formato limpio. Las pruebas no dependen de la red ni de un dispositivo
de audio.

| Área | Qué se verifica |
|---|---|
| `playlist::queue` | Orden, fin de cola, repetición, aleatorio, historial y reordenación |
| `lyrics::lrc` | Marcas `mm:ss.xx`, múltiples marcas, offset, LRC sin sincronía y línea activa |
| `lyrics::store` / `lrclib` | Búsqueda de `.lrc` local, ruta de caché, codificación de URL y extracción de resultados |
| `ui::lyrics_view` | Recarga al cambiar ruta o metadatos; no recarga por diferencias de milisegundos |
| `ui::panel` | Biblioteca completa sin búsqueda, filtrado global, orden y pistas con etiquetas vacías |
| `ui::covers` | Orden de canales y alfa premultiplicado de la superficie Cairo; recorte y escalado |
| `ui::theme` | Acento estable para una carátula de color sólido |
| `library::scanner` | Extensiones, formatos de carátula, recorrido recursivo y omisión de carpetas ocultas |
| `settings` | Defaults, ida y vuelta JSON, campos desconocidos y saneado |
| `utils` | Formato de tiempos, RNG determinista y permutaciones |
| `audio` | Mensajes de error de códec/archivo y estado de reproducción |
| `ui::player_bar` | Icono de volumen según estado |

## Carátulas: el fallo de las portadas grises

Diagnóstico previo al arreglo, con la carátula de *NIGHT DANCER*
(`~/.cache/lira/covers/42ac4f7903167098.png`, 49 % de píxeles con color):

- El render anterior copiaba tres bytes por píxel a una superficie `Rgb24`,
  ignorando el *stride* y el orden de canales de Cairo. La imagen resultante no
  era solo «gris»: los canales estaban entremezclados y las filas desalineadas.
- Para no fiarse de la impresión visual se comparó la captura contra la
  variante correcta y contra el equivalente de la variante corrupta:
  - captura frente a render correcto: **MAE 47,7**.
  - captura frente a render corrupto: **MAE 8,4**.
  Es decir, lo que se veía en pantalla era exactamente el render corrupto.

El arreglo escribe `ARgb32` con alfa premultiplicado, cuatro bytes por píxel,
respetando `ImageSurface::stride()` y el orden de bytes según la endianness.
`covers::load_square` decodifica por contenido (`with_guessed_format`), así que
una carátula guardada con extensión desconocida también se muestra.

Pruebas de regresión añadidas:

- `surface_keeps_cover_colors`: pinta la superficie en otra y comprueba que el
  píxel leído es `B, G, R, A` con los valores originales.
- `transparent_pixels_keep_premultiplied_alpha`: un píxel transparente queda a
  cero, sin colores fantasma.
- `square_image_crops_center_and_scales`: una franja central sobrevive al
  recorte cuadrado y al escalado.

Verificación visual: la captura `docs/screenshots/biblioteca.png` muestra la
carátula de imase con azules, rojos y verdes; el gris solo aparece en las zonas
que ya eran grises en el archivo original.

## Detección automática de archivos nuevos

Carpeta de prueba aislada con dos MP3 y una cola de una pista; después se copió
un tercer MP3 con la aplicación ya abierta:

```bash
BASE=/tmp/opencode/lira-check
mkdir -p "$BASE"/{config/lira,data/lira,cache,music}
cp "$HOME/Música/imase - NIGHT DANCER.mp3" "$BASE/music/"
cp "$HOME/Música/BBpanzu - Bang Bang Bang.mp3" "$BASE/music/"

XDG_CONFIG_HOME="$BASE/config" XDG_DATA_HOME="$BASE/data" \
XDG_CACHE_HOME="$BASE/cache" LIRA_SNAPSHOT="$BASE/novelty.png" \
LIRA_SNAPSHOT_DELAY_MS=48000 RUST_LOG=info ./target/debug/lira
```

Doce segundos después del arranque se copió
`Kocchi no Kento - Hai Yorokonde.mp3` como `Cancion nueva.mp3`. Registro real:

```
20:41:18 biblioteca: 2 pistas (+2, 0 actualizadas, 0 eliminadas, 0 omitidas)
20:41:48 biblioteca: 3 pistas (+1, 0 actualizadas, 0 eliminadas, 0 omitidas)
20:41:48 1 pistas nuevas: se añaden a la cola
```

La copia se hizo a las **20:41:29** y la pista se detectó a las **20:41:48**:
**19 s**, dentro del intervalo de 30 s. La captura de la cola muestra las dos
pistas encoladas (`NIGHT DANCER` y `Hai Yorokonde`) sin cambiar la que sonaba.
El escaneo de arranque y los manuales no añaden nada a la cola: solo la
vigilancia lo hace, y únicamente con pistas que no estaban en la biblioteca
anterior.

## Portada sin aro, widget y transparencia

El aro se retiró en esta iteración: `rotating_cover.rs` ya no contiene
`draw_ring`, `RING_*` ni la fase de animación, y `theme.rs` perdió
`accent_stroke`/`with_luma` y su prueba.

Comprobaciones sobre las capturas reales:

- **Portada limpia**: el píxel inmediatamente exterior al círculo coincide con
  el fondo de la tarjeta (`(34, 34, 37, 220)` en el widget) y no queda ningún
  trazo intermedio. La imagen se recorta en circunferencia (radio 32 px en el
  widget, 150 px en la ventana zen y 23 px en la barra inferior de pantalla
  completa).
- **Giro**: dos capturas separadas ~1 s difieren en la zona de la portada y
  coinciden en el resto. Con «Sin giro» (`rotation_secs = 0`) no se repinta.
- **Imagen del widget**: PNG de **400×112** (la primera versión daba 120 px
  porque el `GtkScale` pedía 32 px de alto; con el tirador a 4 px y el canal a
  3–4 px el alto natural baja a 112). Tarjeta visible de 388×100 con 6 px de
  margen y alfa 220 (0,86) con transparencia, 255 sin ella.
- **Controles del widget**: anterior, pausa/reanudar, siguiente y volumen
  centrados, con la salida en la esquina superior derecha, comprobados por su
  posición en la captura. La salida usa el mismo `exit_widget` que `Esc` y el
  cierre del gestor de ventanas; se probó con un hook temporal
  (`LIRA_WIDGET_EXIT_MS`, retirado después) que el proceso sigue vivo y la
  ventana principal vuelve a presentarse.
- **Transparencia**: `translucent` (por defecto `true`) se guarda en
  `settings.json` y se aplica en vivo con `refresh_frame`. Zen de ventana:
  tarjeta de **400×580** centrada en 420×600 (margen 10), alfa **209**; con el
  interruptor apagado la tarjeta ocupa **420×600** con alfa **255**. Widget:
  alfa **220** o **255**. Pantalla completa: **1366×768** con alfa 255 en las
  esquinas, sin margen ni sombra.
- **Letra activa**: sube de 15 a **17 px** manteniendo el acento y el peso 700.
  En la captura, la banda de tinta de la línea activa mide **17 px** (15 px las
  demás) y su color es `(58, 88, 101)` frente al gris `(110, 110, 112)` de las
  inactivas.

## Modo widget

```bash
LIRA_WIDGET=1 LIRA_AUTOPLAY_FIRST=1 \
LIRA_SNAPSHOT=/tmp/opencode/lira-shots/widget.png \
LIRA_SNAPSHOT_DELAY_MS=2000 ./target/release/lira
```

Resultado: la captura se toma de la ventana del widget (el `LIRA_SNAPSHOT`
elige la ventana pequeña cuando está activa) y mide 400×112. Para cerrar el
widget y volver se usa el botón de salir, `Esc` o el cierre del gestor de
ventanas; los tres llaman a `exit_widget`.

Layout comprobado en la captura y por píxeles:

- La salida está en la esquina superior derecha (botón de 22 px, icono de
  13 px) alineada con el título, no al final de la fila de controles.
- La fila de controles (anterior, pausar/reanudar, siguiente y volumen) queda
  centrada bajo el progreso; antes la salida ocupaba el extremo derecho y
  dejaba un hueco grande.
- El progreso ocupa el ancho de la columna de texto, la tarjeta conserva el
  alfa 220 con transparencia y el tamaño total no cambia (400×112).

La transparencia apagada se prueba con `"translucent": false` en
`settings.json`; el zen de ventana y el widget deben quedar opacos, sin margen
en el zen.

## Datos temporales para las pruebas de interfaz

Las pruebas de esta iteración usaron una copia de la biblioteca real y de los
tres MP3 en `/tmp/opencode/lira-e2e`:

```bash
BASE=/tmp/opencode/lira-e2e
mkdir -p "$BASE"/{config/lira,data/lira,cache/lira,music,shots,logs}
cp "$HOME/Música/"*.mp3 "$BASE/music/"
cp "$HOME/.local/share/lira/library.db" "$BASE/data/lira/library.db"
```

Después se reescribieron las rutas de `tracks` en la base de prueba para que
apuntaran a `$BASE/music`. La configuración de prueba se creó a partir de la del
usuario, apuntando `library_folders` a la carpeta temporal y con una cola de una
pista. Así no se modificó la biblioteca real.

Todas las ejecuciones usan:

```bash
XDG_CONFIG_HOME="$BASE/config" \
XDG_DATA_HOME="$BASE/data" \
XDG_CACHE_HOME="$BASE/cache" \
./target/debug/lira
```

## Autoescaneo y primera ejecución

Caso 1: base con 2 pistas y tres archivos en disco.

```bash
XDG_CONFIG_HOME="$BASE/config" XDG_DATA_HOME="$BASE/data" \
XDG_CACHE_HOME="$BASE/cache" LIRA_TAB=related \
LIRA_SNAPSHOT="$BASE/shots/related-autoscan.png" \
LIRA_SNAPSHOT_DELAY_MS=4000 \
./target/debug/lira
```

Resultado observado:

```
biblioteca en caché: 2 pistas
biblioteca: 3 pistas (+1, 0 actualizadas, 0 eliminadas, 0 omitidas)
```

La captura resultante (900×628) muestra las tres pistas en Relacionado. Es la
evidencia de que los archivos nuevos se detectan al arrancar sin F5.

Caso 2: primera ejecución con base vacía y tres MP3.

```bash
BASE=/tmp/opencode/lira-firstrun
LIRA_TAB=queue LIRA_SNAPSHOT="$BASE/shots/first-run-queue.png" \
LIRA_SNAPSHOT_DELAY_MS=6000 ...
```

Resultado: `biblioteca en caché: 0 pistas` → `biblioteca: 3 pistas (+3)` y la
cola se rellenó automáticamente con las tres pistas. Captura de referencia:
`docs/screenshots/primera-ejecucion.png`.

## Apertura de archivos y carpetas

Se pasaron tres archivos por línea de comandos (`HANDLES_OPEN`) y se capturó la
cola:

```bash
./target/debug/lira "$BASE/music/BBpanzu - Bang Bang Bang.mp3" \
  "$BASE/music/Creepy Nuts - Bling-Bang-Bang-Born.mp3" \
  "$BASE/music/Kocchi no Kento - Hai Yorokonde.mp3"
```

Resultado: las tres pistas aparecen en orden con título, artista, duración y
carátula; la primera se reproduce. Captura:
`/tmp/opencode/lira-e2e/shots/open-multiple-queue.png`.

También se pasó la carpeta completa como argumento:

```bash
./target/debug/lira "$BASE/music"
```

Resultado: se expandieron los tres archivos y se encolaron; captura
`docs/screenshots/abrir-carpeta.png`. La acción «Abrir carpeta…» usa
`scanner::audio_files` y el mismo camino de cola, pero además añade la carpeta a
la biblioteca para conservar metadatos tras reiniciar.

Un archivo copiado fuera de la biblioteca se abrió de forma individual:

```bash
cp "$HOME/Música/BBpanzu - Bang Bang Bang.mp3" /tmp/opencode/lira-outside/
./target/debug/lira "/tmp/opencode/lira-outside/BBpanzu - Bang Bang Bang.mp3"
```

Resultado: título «Bang Bang Bang», artista «BBpanzu», duración 3:01 y carátula
leídos con `lofty`, sin depender de que la carpeta estuviera indexada. Captura:
`/tmp/opencode/lira-e2e/shots/open-outside-queue.png`.

No se automatizó el selector nativo de «Añadir carpeta»; el diálogo llama
directamente a `start_scan`, que es el mismo camino verificado por el
autoescaneo, la primera ejecución y la apertura de carpeta.

## Letras: red real y caché

Se ejecutó con `LIRA_TAB=lyrics`, un archivo por ejecución, y captura a los
9–11 s para dejar tiempo a LRCLIB:

```bash
rm -rf "$BASE/data/lira/lyrics"   # solo para comprobar la red desde cero
LIRA_TAB=lyrics LIRA_SNAPSHOT="$BASE/shots/lyrics-bb.png" \
LIRA_SNAPSHOT_DELAY_MS=9000 \
XDG_CONFIG_HOME="$BASE/config" XDG_DATA_HOME="$BASE/data" \
XDG_CACHE_HOME="$BASE/cache" \
./target/debug/lira "$BASE/music/BBpanzu - Bang Bang Bang.mp3"
```

Resultados:

| Pista | Consulta exacta | Respaldo | Resultado |
|---|---|---|---|
| BBpanzu - Bang Bang Bang | `200` | no necesario | Letra sincronizada |
| Creepy Nuts - Bling-Bang-Bang-Born | `200` | no necesario | Letra sincronizada |
| Kocchi no Kento - Hai Yorokonde | `503` | `/api/search` → `200` | Letra sincronizada |

Las tres quedaron en `$XDG_DATA_HOME/lira/lyrics/` con nombres hash estables.
Una segunda ejecución mostró «Letra · Caché local» sin volver a consultar la
red. La captura de Kocchi con el respaldo es
`docs/screenshots/letras-lrclib.png`.

También se comprobó el caso de una cola restaurada sin metadatos: la primera
consulta podía salir con artista vacío. La vista ahora espera 300 ms si no hay
artista y, cuando la biblioteca completa los datos, incrementa la generación y
recarga. La prueba unitaria
`ui::lyrics_view::tests::same_path_with_new_metadata_reloads_lyrics` cubre la
comparación.

## MPRIS y reproducción de una cola restaurada

Con una pista restaurada en pausa y sin URI cargado:

```bash
gdbus call --session --dest org.mpris.MediaPlayer2.lira \
  --object-path /org/mpris/MediaPlayer2 \
  --method org.mpris.MediaPlayer2.Player.Play
```

Resultado corregido: `PlaybackStatus` pasó a `Playing`; antes fallaba con
`Element failed to change its state`. La consulta de metadatos devolvió:

```text
xesam:title    Bang Bang Bang
xesam:artist   ['BBpanzu']
mpris:length   180584489
mpris:artUrl   file:///.../covers/....png
```

El botón de reproducción de la barra usa el mismo `AudioEngine::set_playing`, así
que queda cubierto por la misma corrección.

## Modo zen

Se verificaron los dos modos con captura interna, el binario release y una pista
real de la cola restaurada:

```bash
LIRA_ZEN=window LIRA_SNAPSHOT="$BASE/shots/zen-window.png" \
LIRA_SNAPSHOT_DELAY_MS=6500 ./target/release/lira &
sleep 3
gdbus call --session --dest org.mpris.MediaPlayer2.lira \
  --object-path /org/mpris/MediaPlayer2 \
  --method org.mpris.MediaPlayer2.Player.Play
```

Resultado: PNG de **420×600** con la tarjeta de **400×580** (margen de 10 px) y
alfa **209** (0,82). La pista es *NIGHT DANCER*; la portada mide 300 px. Con
`"translucent": false` la tarjeta ocupa **420×600** y el alfa es **255**.

Pantalla completa, con el mismo comando y `LIRA_ZEN=fullscreen`: PNG de
**1366×768**, opaco (alfa 255 en las esquinas), sin margen ni sombra. En este
modo se muestra la página de letras (detalle en «Letras a pantalla completa»).

La ventana zen se envuelve en `GtkWindowHandle`, así que se arrastra desde la
portada, los textos o el margen. No se pudo simular el gesto del puntero porque
la sesión no tiene `wtype`/`ydotool`; se comprobó que los botones siguen
recibiendo su clic y que el gesto es el estándar de GTK. Queda como prueba
manual, igual que `Esc`.

Para comprobar la restauración se invocó la acción de la ventana:

```bash
gdbus call --session --dest io.github.xsouls.Lira \
  --object-path /io/github/xsouls/Lira/window/1 \
  --method org.gtk.Actions.Activate exit-zen '[]' '{}'
```

Resultado: la captura posterior fue de **900×628** tanto desde zen ventana como
desde pantalla completa. `Esc` y el botón de restaurar llaman al mismo
`exit_zen`.

## Letras a pantalla completa

Misma pista y misma cola que el modo zen; se arranca directamente en pantalla
completa y se comprueba la captura de 1366×768:

```bash
LIRA_ZEN=fullscreen LIRA_SNAPSHOT="$BASE/shots/zen-fullscreen.png" \
LIRA_SNAPSHOT_DELAY_MS=12000 ./target/release/lira &
sleep 3
gdbus call --session --dest org.mpris.MediaPlayer2.lira \
  --object-path /org/mpris/MediaPlayer2 \
  --method org.mpris.MediaPlayer2.Player.Play
```

- La línea activa es el texto más claro de la zona central: caja de tinta
  **519,298–844,332** (34 px de alto) y color **`(255, 255, 255)`**; las
  inactivas miden ~20 px de tinta y usan el color de primer plano con opacidad
  0,30.
- El rótulo «Letra · …» se oculta en este modo cuando la carga termina; si no
  hay letra o falla la consulta, se muestra centrado con el motivo.
- El relleno superior e inferior es la mitad del alto del área visible, así que
  la primera y la última línea también pueden quedar centradas.
- El desplazamiento entre líneas usa una animación de ~320 ms. No se midió
  fotograma a fotograma; la captura final confirma que la línea activa queda
  centrada.
- **Cambio de modo**: se arrancó en zen ventana, se activó `zen-fullscreen` con
  `gdbus` y la captura posterior fue de **1366×768** con las letras; después,
  `exit-zen` devolvió la ventana a **900×628**.
- El acento dinámico solo tiñe la letra activa del panel: en pantalla completa
  la línea activa es blanca para conservar el contraste.
- El resaltado transiciona: la línea que pasa a ser activa crece desde el tamaño
  de las demás y la que deja de serlo encoge, con un desenlace de ~250 ms (factor
  de escala Pango interpolado); la opacidad y el color ya tenían transición de
  ~150–180 ms.
- Si se entra en pantalla completa con una pista sonando, la vista adopta esa
  pista y carga su letra (probado con `Play` + acción `zen-fullscreen`); sin la
  adopción, la primera vez que se mostraba no se pedía letra y solo se pedía al
  cambiar de canción.

## Variables de desarrollo

- `LIRA_TAB=queue|lyrics|related|info`: pestaña inicial.
- `LIRA_AUTOPLAY_FIRST=1`: reproduce la primera pista con carátula de la
  biblioteca; se usa para capturas reproducibles.
- `LIRA_ZEN=window|fullscreen`: entra en zen al arrancar.
- `LIRA_WIDGET=1`: entra en modo widget al arrancar.
- `LIRA_SNAPSHOT=/ruta.png`: guarda una captura interna; si el modo widget está
  activo, captura esa ventana.
- `LIRA_SNAPSHOT_DELAY_MS=ms`: retrasa la captura para esperar red o escaneo.
- `XDG_CONFIG_HOME` / `XDG_DATA_HOME` / `XDG_CACHE_HOME`: aíslan la prueba.

## Memoria y CPU

Binario release nativo (`target/release/lira`), tema oscuro, Wayland, biblioteca
de 4 pistas y ventana de 900×628. La CPU se calcula con dos lecturas de
`/proc/$PID/stat` separadas 8 s, **12 s después de arrancar**, para no incluir el
trabajo de inicio ni el escaneo periódico de la carpeta (cada 30 s):

```bash
grep -E 'VmRSS|VmHWM' /proc/$PID/status
grep -E '^Rss:|^Pss:' /proc/$PID/smaps_rollup
read -r _ _ _ _ _ _ _ _ _ _ _ _ _ u1 s1 _ < /proc/$PID/stat
sleep 8
read -r _ _ _ _ _ _ _ _ _ _ _ _ _ u2 s2 _ < /proc/$PID/stat
ticks=$(getconf CLK_TCK)
awk -v u1="$u1" -v s1="$s1" -v u2="$u2" -v s2="$s2" -v hz="$ticks" \
  'BEGIN { printf "CPU: %.2f %%\n", ((u2+s2)-(u1+s1))/hz/8*100 }'
```

| Estado | RSS | PSS | CPU |
|---|---:|---:|---:|
| Reposo, sin giro | 73,6 MB | 53,8 MB | 0,75 % |
| Reposo, giro activo | 72,9 MB | 53,2 MB | 17,6 % |
| Reproduciendo, sin giro | 80,2 MB | 60,2 MB | 3,25 % |
| Reproduciendo, giro activo | 79,6 MB | 59,8 MB | 15,1 % |
| Widget, sin giro | 77,9 MB | 59,4 MB | 2,5 % |
| Widget, giro activo | 77,8 MB | 59,3 MB | 7,4 % |
| Zen ventana, sin giro | 78,5 MB | 60,5 MB | 5,2 % |

En esta sesión **el objetivo de ≤50 MB de PSS no se cumple** (53–60 MB). No es
una regresión del código: el binario de la iteración anterior, medido en la misma
sesión, también da ~53 MB de PSS, frente a los 35–41 MB documentados antes. El
PSS reparte las páginas de las bibliotecas entre los procesos que las comparten,
así que cambia con el sistema y con cuántas aplicaciones GTK haya abiertas; el
RSS es más estable. Se documentan los valores reales y no se promete el objetivo.

El giro Cairo es el coste principal de CPU (15–18 %). «Sin giro» lo reduce a
0,75–3,25 %; el widget con giro gasta menos (7,4 %) porque su portada mide 64 px.
El escaneo de la carpeta cada 30 s añade un pico aislado de ~6–8 % durante unos
segundos: por eso la muestra se toma entre los segundos 12 y 20.

## Escáner, reproducción y Flatpak

El escáner se puede probar de forma headless:

```bash
rm -f /tmp/opencode/lira-scan-smoke.db*
XDG_CACHE_HOME=/tmp/opencode/lira-cache \
LIRA_DB=/tmp/opencode/lira-scan-smoke.db \
  cargo run --example scan_smoke --offline -- /tmp/opencode/lira-fixtures
```

La reproducción headless se prueba con `examples/audio_smoke`; los seis formatos
válidos y el MP3 corrupto ya quedaron verificados en la iteración anterior.
Para Flatpak, el comando reproducible es:

```bash
flatpak-builder --user --install --force-clean \
  build-dir io.github.xsouls.Lira.json
flatpak run io.github.xsouls.Lira
```

Resultado de esta iteración: el comando terminó con **código 0** e instaló
`app/io.github.xsouls.Lira/x86_64/master` (versión 0.1.0). `flatpak run
io.github.xsouls.Lira` arranca y escanea la biblioteca; el registro mostró
`biblioteca en caché: 4 pistas` y `biblioteca: 4 pistas (+0, 0 actualizadas,
0 eliminadas, 0 omitidas)`. El metainfo instalado
en `/app/share/metainfo/` coincide byte a byte con
`data/io.github.xsouls.Lira.metainfo.xml`.

Dos avisos observados dentro del sandbox, sin efecto en el uso:

- `Gtk-WARNING: Locale not supported by C library`: el runtime no incluye los
  locales del host y GTK usa `C`. Las cadenas de la interfaz son propias y los
  tiempos se formatean en el código, así que no cambia lo que se ve.
- La captura interna (`LIRA_SNAPSHOT`) no puede escribir en `/tmp/opencode`
  porque el sandbox tiene su propio `/tmp`; las capturas documentadas se hacen
  con el binario nativo.

Las limitaciones del portal (rutas que cambian entre sesiones, solo `xdg-music`
y `xdg-download` de solo lectura) están en `docs/PROJECT_STATUS.md`.

## Pendiente de automatización

- Selector nativo de carpetas: depende de la sesión gráfica; se verificó la
  lógica común de escaneo y cola.
- Pulsación física de `Esc` en Wayland: se usó la acción `exit-zen` equivalente.
- Arrastre con el puntero del zen y del widget (`GtkWindowHandle`): la sesión no
  tiene `wtype`/`ydotool`; se verificó la estructura y que los botones siguen
  funcionando. Prueba manual pendiente.
- Conmutador «Transparencia en zen y widget» del menú: se probó el efecto
  cambiando `translucent` y recapturando; el clic en el menú activa la misma
  acción `win.translucent`.
- LRCLIB con servidor simulado: se probó contra el servicio real, incluido el
  caso `503` con respaldo.
- Flatpak en un equipo sin sesión GNOME: el manifiesto está preparado, pero la
  prueba de esta iteración se limita al host Wayland actual.
