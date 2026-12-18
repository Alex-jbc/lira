# Estado del proyecto

## Compatibilidad actual

Lira comparte el código de Linux y Windows x64. La [guía de Windows](WINDOWS.md)
describe la distribución con MSYS2 UCRT64. En Linux se puede compilar con
Cargo. Esta copia contiene un manifiesto Flatpak vacío, por lo que el estado
de Flatpak descrito abajo corresponde al entorno original.

## Informe original de Fedora del 24 de octubre de 2026

Fases 0 a 7 **implementadas** y verificadas con compilación nativa en Fedora 44.
Lira reproduce audio local, indexa una biblioteca por carpetas, muestra letras
locales o de LRCLIB, integra MPRIS, ofrece temas y modo zen, y se empaqueta como
Flatpak desde el código fuente.

Esta iteración aplica los ajustes pedidos tras usar la aplicación: se retira el
aro de la portada, el zen de ventana se puede arrastrar, se añade un **modo
widget** de 400×112, la transparencia del zen de ventana y del widget se
controla con un interruptor persistente, y la línea activa de las letras es más
grande. Después se añaden las **letras a pantalla completa** al estilo de un
reproductor y se equilibra el widget: la salida pasa a la esquina superior
derecha y los controles quedan centrados. Se mantiene lo cerrado antes:
carátulas correctas, autoescaneo cada 30 s, ecualizador descartado y portada
circular.

## Entorno verificado

| Elemento | Valor |
|---|---|
| SO | Fedora Linux 44 Workstation |
| Sesión | Wayland (`wayland-0`) |
| GTK / libadwaita (host) | 4.22.5 / 1.9.4 |
| GStreamer (host) | 1.28.8 |
| SQLite / libsoup (host) | 3.51.2 / 3.6.6 |
| SDK 50 (alternativa) | GTK 4.22.5; GStreamer 1.26.11 |
| PipeWire | 1.6.9 (compatibilidad PulseAudio) |
| Rust | 1.99.1 (rustup, `~/.cargo/bin`) |
| Flatpak | 1.18.4; `org.gnome.Platform 50` y SDK 50 instalados |
| Hardware | Celeron N4000, 2 núcleos, 3.7 GB RAM |
| Red | crates.io y LRCLIB accesibles |

## Decisiones aprobadas

- Cuatro pestañas: **Cola, Letras, Relacionado, Info**.
- Idioma de la interfaz: **español**; cadenas centralizadas en el código.
- Persistencia: **SQLite** para biblioteca/índices; **JSON** para preferencias y
  cola.
- Stack: Rust + GTK4 + libadwaita + GStreamer + MPRIS + Flatpak.
- Nombre **Lira**, `APP_ID = io.github.xsouls.Lira`.
- Licencia **GPL-3.0-or-later**.
- Modo zen en ventana de **420×600** con portada de 300 px; pantalla completa
  con **letras grandes** centradas (línea activa en blanco), barra inferior con
  portada de 46 px, transporte y progreso.
- **Sin aro**: la portada es un círculo limpio que ocupa todo el radio; el aro
  de acento y su animación se retiraron a petición del usuario.
- **Zen de ventana arrastrable** con `GtkWindowHandle`; sin «siempre encima» ni
  posición recordada (Wayland).
- **Modo widget** de **400×112** con portada de 64 px, título, artista,
  progreso, transporte y volumen; salida en la esquina superior derecha y
  controles centrados.
- **Transparencia** activa por defecto en zen de ventana y widget,
  conmutable desde el menú (`translucent` en `settings.json`).
- La vigilancia de carpetas corre **cada 30 s**; solo la vigilancia añade las
  pistas nuevas a la cola, y siempre al final.
- El ecualizador animado queda **descartado** por decisión del usuario; no se
  añade análisis de espectro al conducto de GStreamer.

## Estructura implementada

```
src/
  app/        application.rs (acciones, CLI, escaneo), state.rs (PlayerModel)
  audio/      engine.rs (playbin3), mod.rs (errores)
  library/    model.rs, db.rs (SQLite), scanner.rs (lofty + carátulas)
  lyrics/     lrc.rs (parser), store.rs (local/caché/LRCLIB), lrclib.rs
  playlist/   queue.rs (cola, aleatorio, repetición)
  settings/   mod.rs, store.rs (JSON atómico)
  mpris.rs    interfaz MPRIS con zbus
  ui/         window.rs, zen.rs, widget.rs, panel.rs, now_playing.rs,
              player_bar.rs, rotating_cover.rs, cover_cell.rs,
              lyrics_view.rs, theme.rs
  utils/      paths.rs, time.rs, rng.rs
data/         style.css, .desktop, metainfo, icono
examples/     audio_smoke.rs, scan_smoke.rs
scripts/      cargo-sdk.sh, make-fixtures.sh
docs/         ARCHITECTURE.md, PROJECT_STATUS.md, TESTING.md, screenshots/
```

## Verificado en esta iteración

- `cargo build --release` nativo: correcto en **1m28s** (compilación completa del código final).
- `cargo test`: **74 superadas, 0 fallidas**.
- `cargo clippy --all-targets`: sin avisos.
- `cargo fmt -- --check`: limpio.
- **Carátulas grises**: el render antiguo copiaba tres bytes por píxel en una
  superficie `Rgb24` ignorando el *stride*. Comparado con la captura real, el
  error medio absoluto era **8,4** frente a **47,7** del render correcto: lo
  que se veía era exactamente el render corrupto. Ahora se escribe `ARgb32`
  con alfa premultiplicado y orden de bytes por endianness, y la carátula se
  decodifica por contenido (`with_guessed_format`). Tres pruebas de regresión
  cubren el orden de canales, el alfa y el recorte cuadrado. Captura final:
  `docs/screenshots/biblioteca.png` (azules y rojos reales de la portada).
- **Novedades en la carpeta**: con la app abierta, un MP3 copiado a la carpeta
  se detectó en **19 s** (intervalo de 30 s) y se añadió al final de la cola
  sin tocar la pista actual:
  `biblioteca: 3 pistas (+1)` y `1 pistas nuevas: se añaden a la cola`. Los
  escaneos de arranque y manuales no modifican la cola.
- **Aro retirado**: `rotating_cover.rs` ya no tiene `draw_ring`, `RING_*` ni
  la fase; `theme.rs` perdió `accent_stroke`/`with_luma` y su prueba. En la
  captura de la biblioteca la portada llega al borde del círculo y el píxel
  exterior es el fondo de la tarjeta, sin trazo intermedio.
- **Zen de ventana movible**: la página zen se envuelve en `GtkWindowHandle`
  dentro del `GtkStack`; arrastrar desde la portada, los textos o el margen
  mueve la ventana, y los botones siguen recibiendo su clic. Sin `wtype` en la
  sesión no se pudo simular el arrastre con el puntero: queda como verificación
  manual, igual que `Esc`.
- **Modo widget**: ventana de **400×112** (la primera versión medía 120 px
  porque el `GtkScale` pedía 32 px de alto; con el tirador a 4 px y el canal a
  3–4 px baja a 112). La fila de controles queda centrada y la salida pasa a
  la esquina superior derecha (botón de 22 px). Controles verificados en la
  captura (anterior, pausa, siguiente, volumen y salir) y la vuelta a la
  ventana principal probada cerrando el widget: el proceso sigue vivo y la
  ventana normal se presenta.
- **Transparencia**: zen de ventana con tarjeta de **400×580** centrada en
  420×600 (margen de 10 px), alfa **209** y sombra; al desactivarla la tarjeta
  ocupa 420×600 con alfa **255**. Widget con tarjeta de alfa **220** o **255**
  según el interruptor. Pantalla completa de **1366×768** completamente opaca.
- **Letras a pantalla completa**: captura de **1366×768** con las líneas
  centradas. La activa mide **34 px** de tinta (fuente de 36 px, peso 800) y
  es blanca `(255, 255, 255)`; las inactivas, 20 px de tinta (fuente de 24 px)
  con opacidad 0,30. El rótulo de la fuente se oculta cuando la letra ya está
  cargada y la barra inferior usa una portada de 46 px. Se probó el cambio
  ventana → pantalla completa con `gdbus` (la captura pasa a 1366×768) y la
  salida con `exit-zen` (vuelve a 900×628).
- **Letra activa del panel**: la banda de tinta de la línea activa mide **17 px**
  frente a 15 px de las demás, y usa el acento de la carátula (`(58, 88, 101)`
  teal en *NIGHT DANCER*). El acento dinámico solo tiñe las letras del panel;
  la pantalla completa usa el blanco de primer plano.
- **Resaltado con transición**: la línea que pasa a ser activa crece desde el
  tamaño de las demás y la anterior encoge, con desenlace de ~250 ms. Además, al
  entrar en pantalla completa con una pista sonando, la vista adopta la pista
  actual y carga su letra.
- **Flatpak**: `flatpak-builder --user --install --force-clean` terminó con
  código 0 e instaló la versión 0.1.0. `flatpak run io.github.xsouls.Lira`
  arranca y escanea la biblioteca (`4 pistas (+0, 0 actualizadas, 0 eliminadas,
  0 omitidas)`); el metainfo instalado coincide con el del repositorio. Solo
  aparece el aviso de *locale* del sandbox, documentado en `TESTING.md`.
- **Memoria release** con 4 pistas (medida 12 s después de arrancar, 8 s de
  muestra): reposo sin giro **73,6 MB RSS / 53,8 MB PSS / 0,75 %**;
  reposo con giro **72,9 / 53,2 MB / 17,6 %**; reproduciendo sin giro
  **80,2 / 60,2 MB / 3,25 %**; reproduciendo con giro **79,6 / 59,8 MB /
  15,1 %**; widget sin giro **77,9 / 59,4 MB / 2,5 %**; widget con giro
  **77,8 / 59,3 MB / 7,4 %**; zen ventana sin giro **78,5 / 60,5 MB**. El PSS
  de esta sesión es mayor que el de la iteración anterior; el binario anterior
  medido en la misma sesión también da ~53 MB, así que no es una regresión del
  código. El escaneo de la carpeta cada 30 s añade un pico aislado de ~6–8 %
  durante unos segundos.

## Capturas verificadas

Todas son capturas internas (`LIRA_SNAPSHOT`) del binario release. Las
imágenes fijas se toman con «Sin giro» para congelar el fotograma; la
animación se comprobó aparte comparando dos capturas.

- `docs/screenshots/biblioteca.png` (900×628): *Bang Bang Bang* sonando,
  portada circular **sin aro** y cola de 4 pistas.
- `docs/screenshots/letras-lrclib.png` (900×628): letras de NIGHT DANCER desde
  la caché local, con la línea activa en teal y **17 px**.
- `docs/screenshots/zen-ventana.png` (420×600): zen compacto **translúcido**
  (tarjeta de 400×580, alfa 0,82) con NIGHT DANCER y los tres controles.
- `docs/screenshots/zen-pantalla-completa.png` (1366×768): letras a pantalla
  completa con la línea activa en blanco y el resto atenuado; barra inferior
  con portada, título, transporte y progreso.
- `docs/screenshots/widget.png` (400×112): modo widget translúcido con la
  salida arriba a la derecha y los controles centrados, compuesto sobre un
  fondo oscuro para que se aprecie el alfa; el PNG interno se guarda con
  transparencia.
- `docs/screenshots/primera-ejecucion.png` (900×628): base vacía; el escaneo
  rellenó la cola con las 4 pistas.
- `docs/screenshots/abrir-carpeta.png` (900×628): 4 pistas encoladas al abrir
  una carpeta por línea de comandos.

## Fases

- [x] F0 estructura + preferencias + tema base.
- [x] F1 MVP de reproducción.
- [x] F2 biblioteca local: SQLite, escáner incremental, metadatos, carátulas,
      búsqueda y orden.
- [x] F3 cola/favoritos completos en UI y persistencia.
- [x] F4 letras y karaoke local + LRCLIB + caché.
- [x] F5 acabado visual: portada circular, color dinámico y modo zen.
- [x] F6 MPRIS, notificaciones y teclas multimedia.
- [x] F7 Flatpak y documentación.

## Pendiente / límites honestos

- [ ] **Objetivo de ≤50 MB de PSS**: **no se cumple** en esta medición
      (53–60 MB). El binario de la iteración anterior, medido en la misma
      sesión, da ~53 MB: la diferencia respecto a los 35–41 MB documentados
      antes viene del sistema y de las páginas compartidas, no de este código.
      El giro Cairo sigue siendo el coste principal de CPU (15–18 %); «Sin
      giro» baja a 0,75–3,25 % (2,5 % en el widget).
- [ ] **Arrastre del zen y del widget**: el gesto con el puntero no se pudo
      simular (no hay `wtype`/`ydotool` en la sesión). Se verificó que la
      ventana se crea con `GtkWindowHandle` y que los botones siguen
      funcionando; la prueba manual queda pendiente.
- [ ] **Widget y zen sin «siempre encima» ni posición recordada**: Wayland no
      permite posicionar toplevels y `gtk4-layer-shell` no es dependencia.
- [ ] **Transparencia sin compositor**: las esquinas y el fondo translúcido se
      verían negros.
- [ ] **Ecualizador**: se implementó una animación sintética bajo la portada y
      se retiró a petición del usuario. No queda código ni widget.
- [ ] **Jamendo**: se evaluó el streaming; la API exige un `client_id` propio
      (devportal.jamendo.com) y responde «Jamendo Api Invalid Client Id Error»
      sin él. El CDN sirve audio con HTTP 200 y el runtime Flatpak incluye
      `libgstsoup`, así que es viable más adelante, pero no se implementa
      ahora.
- [ ] El diálogo «Añadir carpeta» no se automatizó con un selector nativo en
      las pruebas; se verificó el mismo `start_scan` mediante autoescaneo,
      primera ejecución y argumentos de carpeta. La ruta del diálogo es una
      envoltura directa sobre esa función.
- [ ] La salida del zen se verificó invocando la acción `exit-zen`; no se
      simuló una pulsación física de `Esc` porque la sesión Wayland no tiene
      `wtype`/`ydotool`. El atajo y la acción comparten el mismo `exit_zen`.
- [ ] El escáner ignora enlaces simbólicos y carpetas ocultas.
- [ ] Las pistas de unidades desconectadas se eliminan de la base al escanear
      y reaparecen al reconectar y actualizar.
- [ ] En Flatpak, las rutas del portal pueden cambiar entre sesiones; el
      manifiesto solo garantiza `xdg-music` y `xdg-download` de solo lectura.

## Comandos de comprobación

```bash
cargo build --release
cargo test
cargo clippy --all-targets
cargo fmt -- --check
```

Las pruebas de interfaz y red usan una biblioteca temporal para no modificar
`~/.local/share/lira`; los comandos exactos están en `docs/TESTING.md`.
