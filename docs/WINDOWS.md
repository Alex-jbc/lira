# Lira para Windows x64

## Usar el paquete

1. Extrae el ZIP completo en una carpeta local.
2. Abre `bin\lira.exe`. Puedes crear un acceso directo a ese archivo.
3. Usa `Ctrl+O` para elegir pistas o **Menú → Abrir carpeta** para cargar un álbum.
   Para indexar sin sustituir la cola, usa `Ctrl+Shift+O`.

Conserva juntas las carpetas `bin`, `lib`, `etc` y `share`.
El paquete incluye GTK, libadwaita, SQLite, GStreamer y sus complementos.
El ejecutable se genera sin firma digital.

Las preferencias y la cola se guardan en `%LOCALAPPDATA%\Lira\settings.json`.
En la misma carpeta están `library.db`, las letras en `lyrics` y las portadas
en `cache\covers`. Reemplazar la carpeta del programa conserva esos datos.
Si vienes de Linux, vuelve a seleccionar las carpetas de música con las rutas de Windows.

Los atajos de la ventana funcionan en ambas plataformas. MPRIS, las teclas
multimedia globales y las notificaciones de cambio de pista se integran solo
en Linux. La transparencia depende del compositor y el controlador gráfico.

## Widget flotante

Activa **Menú → Modo widget · Siempre encima** para usar los controles sobre
las ventanas normales. Arrastra la tarjeta desde una zona libre para moverla.
Pulsa **Esc**, **Alt + F4** o el botón de restaurar para regresar a la ventana
principal. El escritorio seguro, otras ventanas fijadas y la pantalla completa
exclusiva pueden ocultar el widget.

Solo en el widget de Windows, la portada es fija y el progreso se consulta una
vez por segundo. La ventana normal recupera su frecuencia de cuatro consultas
por segundo y mantiene tu preferencia de giro.

![Lira en Windows reproduciendo una pista de prueba](screenshots/windows.png)

## Compilar desde el código

Usa [MSYS2](https://www.msys2.org/) y abre la terminal **UCRT64** de 64 bits.
Ejecuta `pacman -Syu` y, si MSYS2 pide cerrar la terminal, vuelve a abrirla
y repite la actualización. Instala las dependencias en UCRT64.

```bash
pacman -S --needed mingw-w64-ucrt-x86_64-{rust,gcc,pkgconf,libadwaita,adwaita-icon-theme,sqlite,libsoup3,glib-networking,gst-plugins-good,gst-plugins-bad}
```

Desde el directorio que contiene `Cargo.toml`, comprueba el entorno.
Se necesita Rust 1.92 o posterior con destino `x86_64-pc-windows-gnu`,
GTK 4.22 o posterior y libadwaita 1.9 o posterior.

```bash
rustc -vV
pkg-config --modversion gtk4 libadwaita-1 gstreamer-1.0 libsoup-3.0 sqlite3
cargo test --locked
cargo run --locked
cargo build --release --locked
powershell.exe -NoProfile -File scripts/package-windows.ps1
```

El script copia las dependencias en `target/lira-windows-x86_64`. Si esa carpeta
ya existe, indica otra con `-Destination target/lira-nueva`. Comprime la carpeta
completa para distribuirla. Para depurar, `cargo run` muestra los mensajes en
la terminal. La compilación de distribución abre solo la ventana del reproductor.

## Verificar audio y biblioteca

Prueba con una carpeta y una pista locales de más de cinco segundos.
Usa comillas para las rutas con espacios.

```bash
cargo run --locked --example scan_smoke -- 'C:\Musica'
cargo run --locked --example audio_smoke -- 'C:\Musica\Mi canción.mp3' 5
```

El segundo comando comprueba que avance la posición, salta a 1,5 segundos
y cambia el volumen del reproductor. Si faltan códecs, comprueba que el ZIP
se extrajo completo y que `lib\gstreamer-1.0` contiene los complementos.
En desarrollo, revisa que `which cargo` y `which pkg-config` apunten a
`/ucrt64/bin`. Evita mezclar bibliotecas MSVC, MINGW64 y UCRT64.
