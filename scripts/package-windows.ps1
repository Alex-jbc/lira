# Ejecutar desde la raiz del proyecto, con UCRT64 en PATH.
param(
    [string]$Executable = 'target\release\lira.exe',
    [string]$Destination = 'target\lira-windows-x86_64'
)
$ErrorActionPreference = 'Stop'
$bin = Split-Path (Get-Command pkgconf.exe -CommandType Application).Source
$prefix = Split-Path $bin
if ((Split-Path $prefix -Leaf) -ne 'ucrt64') {
    throw "Abre la terminal MSYS2 UCRT64. pkgconf se encontro en $bin"
}
if (Test-Path -LiteralPath $Destination) {
    throw "El destino ya existe. Usa otra carpeta con -Destination para evitar mezclar versiones."
}
$exe = Get-Item -LiteralPath $Executable
$out = (New-Item -ItemType Directory -Path $Destination).FullName

function Copy-LiraRuntimeFile([string]$RelativePath) {
    $source = Join-Path $prefix $RelativePath
    $target = Join-Path $out $RelativePath
    [void][IO.Directory]::CreateDirectory((Split-Path $target))
    Copy-Item -LiteralPath $source -Destination $target -Recurse
}

[void][IO.Directory]::CreateDirectory("$out\bin")
Copy-Item -LiteralPath $exe.FullName -Destination "$out\bin\lira.exe"
Copy-Item -LiteralPath LICENSE -Destination $out
Copy-Item -LiteralPath docs\WINDOWS.md -Destination $out
[void][IO.Directory]::CreateDirectory("$out\screenshots")
Copy-Item -LiteralPath docs\screenshots\windows.png -Destination "$out\screenshots"

# Solo los plugins de reproduccion local. Incluye AAC, WASAPI y DirectSound.
$plugins = @(
    'coreelements', 'playback', 'typefindfunctions', 'autodetect', 'audioconvert',
    'audioresample', 'audioparsers', 'volume', 'directsound', 'wasapi', 'wasapi2',
    'flac', 'ogg', 'vorbis', 'opus', 'opusparse', 'wavparse', 'mpg123', 'id3demux',
    'isomp4', 'faad', 'matroska', 'apetag', 'pbtypes'
)
foreach ($plugin in $plugins) {
    Copy-LiraRuntimeFile "lib\gstreamer-1.0\libgst$plugin.dll"
}
Copy-LiraRuntimeFile 'lib\gio\modules\libgioopenssl.dll'
Copy-LiraRuntimeFile 'etc\ssl\cert.pem'
Copy-LiraRuntimeFile 'share\icons\Adwaita'
Copy-LiraRuntimeFile 'share\icons\hicolor\index.theme'
Copy-LiraRuntimeFile 'share\glib-2.0\schemas\gschemas.compiled'
Copy-LiraRuntimeFile 'share\licenses'
$pixbuf = 'lib\gdk-pixbuf-2.0\2.10.0'
foreach ($loader in 'libpixbufloader-png', 'libpixbufloader-jpeg', 'pixbufloader_svg') {
    Copy-LiraRuntimeFile "$pixbuf\loaders\$loader.dll"
}
# GdkPixbuf escribe rutas absolutas si los modulos estan fuera de su prefijo.
$env:GDK_PIXBUF_MODULEDIR = "$out\$pixbuf\loaders"
$env:GDK_PIXBUF_MODULE_FILE = "$out\$pixbuf\loaders.cache"
& "$bin\gdk-pixbuf-query-loaders.exe" --update-cache
if ($LASTEXITCODE) { throw 'Error al generar loaders.cache' }
$cache = [IO.File]::ReadAllText($env:GDK_PIXBUF_MODULE_FILE)
$cache = $cache -replace '(?m)^# LoaderDir = .*$', '# LoaderDir = lib/gdk-pixbuf-2.0/2.10.0/loaders'
$cache = $cache -replace '(?m)^"[^"]*[/\\](libpixbufloader-png|libpixbufloader-jpeg|pixbufloader_svg)\.dll"', '"lib\\gdk-pixbuf-2.0\\2.10.0\\loaders\\$1.dll"'
if ([regex]::Matches($cache, '(?m)^"lib\\\\gdk-pixbuf-2\.0').Count -ne 3) {
    throw 'No se pudieron preparar los tres cargadores de imagenes'
}
[IO.File]::WriteAllText($env:GDK_PIXBUF_MODULE_FILE, $cache)

# Resolver tambien las dependencias transitivas de los plugins cargados por DLL.
$pending = @(Get-ChildItem -Path $out -File -Recurse -Include *.exe,*.dll).FullName
while ($pending) {
    $imports = & "$bin\objdump.exe" -p @pending
    if ($LASTEXITCODE) { throw 'No se pudieron leer las importaciones PE' }
    $pending = @(
        foreach ($line in $imports) {
            if ($line -notmatch 'DLL Name:\s+([^\s\\/]+\.dll)\s*$') { continue }
            $dll = $Matches[1]
            if (Test-Path -LiteralPath "$out\bin\$dll") { continue }
            if (Test-Path -LiteralPath "$bin\$dll") {
                Copy-LiraRuntimeFile "bin\$dll"
                "$out\bin\$dll"
            } elseif ($dll -notmatch '^(api|ext)-ms-' -and
                      !(Test-Path -LiteralPath "$env:SystemRoot\System32\$dll")) {
                throw "Dependencia de Windows no encontrada: $dll"
            }
        }
    )
}
Write-Host "Listo: $out\bin\lira.exe"
