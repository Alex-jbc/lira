<p align="center">
  <img src="data/io.github.xsouls.Lira.svg" alt="" width="96">
</p>

<h1 align="center">Lira</h1>

<p align="center">
  Reproductor de música local para Windows y Linux<br>
  <a href="https://github.com/Alex-jbc/lira/releases/latest">Descargas</a>
  · <a href="#primeros-pasos">Primeros pasos</a>
  · <a href="#compilar-desde-el-código">Compilar</a>
</p>

Lira organiza las canciones de tu equipo, recupera la cola al volver a abrirlo
y muestra las letras al ritmo de la música. Escucha un álbum en la ventana
principal, deja los controles a mano en el widget o pasa a pantalla completa
para seguir la letra.

![Biblioteca y controles de reproducción de Lira](docs/screenshots/biblioteca.png)

## Descargas

| Sistema | Última versión | Cómo abrirla |
|---|---|---|
| Windows x64 | [Descargar ZIP](https://github.com/Alex-jbc/lira/releases/latest/download/lira-windows-x86_64.zip) | Extrae **toda la carpeta** y abre `bin\lira.exe`. |
| Fedora 44 x86_64 | [Descargar TAR.GZ](https://github.com/Alex-jbc/lira/releases/latest/download/lira-fedora44-x86_64.tar.gz) | Instala las bibliotecas de Fedora y ejecuta `./usr/bin/lira` desde la carpeta extraída. |

Windows incluye las bibliotecas necesarias. El ejecutable se distribuye sin
firma digital. Cada [versión](https://github.com/Alex-jbc/lira/releases)
incluye un archivo `SHA256SUMS.txt` para comprobar las descargas.

<details>
<summary>Instalar las dependencias y abrir Lira en Fedora 44</summary>

Desde el directorio donde descargaste el paquete, ejecuta

```bash
sudo dnf install gtk4 libadwaita sqlite-libs libsoup3 gstreamer1 \
  gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugins-bad-free
mkdir -p lira
tar -xzf lira-fedora44-x86_64.tar.gz -C lira
./lira/usr/bin/lira
```

Los formatos disponibles dependen de los complementos de GStreamer instalados.
Si necesitas códecs adicionales, comprueba la disponibilidad de
`gstreamer1-plugin-libav` en tus repositorios.

</details>

## Primeros pasos

1. En el menú, elige **Abrir carpeta** para reproducir un álbum o usa
   **Ctrl + O** para seleccionar canciones.
2. Con **Ctrl + Mayús + O** añade carpetas a la biblioteca sin interrumpir la
   reproducción. Lira comprueba si hay canciones nuevas cada 30 segundos.
3. En **Relacionado** busca por artista, álbum o título. Puedes marcar favoritos,
   reorganizar la cola y activar el modo aleatorio o la repetición.

Lira admite MP3, WAV, FLAC, Ogg Vorbis, Opus y audio AAC en M4A o MP4.
Para ver letras sin conexión, coloca un archivo `Canción.lrc` junto a
`Canción.mp3`. Si no hay letra local ni en caché, **Letras en línea** permite
consultar LRCLIB con los datos de la pista. Puedes desactivar la opción en el menú.

## Widget flotante en Windows

![Widget de Lira en Windows con una pista en reproducción](docs/screenshots/widget-windows.png)

Elige **Menú → Modo widget · Siempre encima**. Arrastra la tarjeta desde
una zona libre para colocarla donde te resulte cómoda. Puedes cambiar de pista,
pausar, ajustar el volumen y saltar a otra parte de la canción. Pulsa **Esc**
o el botón de restaurar para volver a la ventana principal.

La tarjeta de 400 × 112 mantiene la portada fija y consulta el progreso una vez
por segundo. Windows conserva el widget sobre las ventanas normales sin que
Lira tenga que pedir el foco continuamente. El escritorio seguro, la pantalla
completa exclusiva y otras ventanas fijadas pueden cubrirlo.

En Linux, el widget conserva el comportamiento del gestor de ventanas y la
velocidad de giro elegida. Lira se integra con el escritorio a través de MPRIS,
las teclas multimedia y las notificaciones de cambio de pista.

## Modo zen y letras

| Ventana compacta | Letras en pantalla completa |
|---|---|
| ![Modo zen](docs/screenshots/zen-ventana.png) | ![Letra sincronizada](docs/screenshots/zen-pantalla-completa.png) |

| Tecla | Acción |
|---|---|
| Espacio o F10 | Reproducir o pausar |
| ← / → | Retroceder o avanzar 5 segundos |
| Ctrl + ← / → | Pista anterior o siguiente |
| ↑ / ↓ | Subir o bajar el volumen |
| Ctrl + S / Ctrl + R | Alternar aleatorio o repetición |
| F5 | Actualizar la biblioteca |
| Z / F11 | Modo zen en ventana o a pantalla completa |
| Esc | Volver al reproductor principal |

## Compilar desde el código

Lira utiliza Rust 1.92 o posterior, GTK 4.22, libadwaita 1.9, GStreamer,
SQLite y libsoup 3. Las dos plataformas comparten la misma base de código.

**Windows x64** · Sigue la [guía de MSYS2 UCRT64](docs/WINDOWS.md) para
instalar las bibliotecas, compilar y crear el paquete portátil.

**Fedora 44** · Instala las dependencias de reproducción indicadas arriba y
ejecuta desde la raíz del repositorio

```bash
sudo dnf install cargo gcc gcc-c++ pkgconf-pkg-config gtk4-devel \
  libadwaita-devel gstreamer1-devel gstreamer1-plugins-base-devel \
  sqlite-devel libsoup3-devel
cargo test --locked
cargo build --release --locked
./target/release/lira
```

El [flujo de GitHub Actions](.github/workflows/build.yml) prueba las dos
plataformas. Una etiqueta `vX.Y.Z` que coincida con la versión de
`Cargo.toml` publica ambos paquetes en Releases si las pruebas pasan.

## Datos y documentación

En Windows, las preferencias, la cola y la biblioteca se guardan en
`%LOCALAPPDATA%\Lira`. En Linux, Lira usa los directorios XDG de
configuración, datos y caché. Al cambiar de sistema, vuelve a seleccionar
las carpetas de música para que Lira conozca las nuevas rutas.

[Arquitectura](docs/ARCHITECTURE.md) · [Pruebas](docs/TESTING.md) · [Licencia GPL-3.0 o posterior](LICENSE)
