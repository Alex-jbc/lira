# Validar el paquete extraido sin usar las DLL de MSYS2 ni el perfil del usuario.
param([string]$Bundle = 'target\lira-windows-x86_64', [switch]$Widget)
$ErrorActionPreference = 'Stop'
$exe = (Get-Item -LiteralPath "$Bundle\bin\lira.exe").FullName
$testDir = (New-Item -ItemType Directory -Path "target\smoke-$([guid]::NewGuid())").FullName
$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
$env:LOCALAPPDATA = $testDir
$env:GST_REGISTRY_1_0 = "$testDir\registry.bin"
$env:LIRA_SNAPSHOT = "$testDir\lira.png"
$env:LIRA_WIDGET = if ($Widget) { '1' } else { $null }
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class LiraWindow {
    [DllImport("user32.dll", EntryPoint = "GetWindowLongW")]
    public static extern int GetWindowLong(IntPtr window, int index);
    public static bool Topmost(IntPtr window) {
        const int GWL_EXSTYLE = -20, WS_EX_TOPMOST = 8;
        return (GetWindowLong(window, GWL_EXSTYLE) & WS_EX_TOPMOST) != 0;
    }
}
'@
foreach ($key in 'GDK_PIXBUF_MODULE_FILE','GDK_PIXBUF_MODULEDIR','GSETTINGS_SCHEMA_DIR',
                   'GTK_DATA_PREFIX','XDG_DATA_DIRS','GIO_MODULE_DIR','GST_PLUGIN_PATH',
                   'GST_PLUGIN_PATH_1_0','GST_PLUGIN_SCANNER','GST_PLUGIN_SCANNER_1_0') {
    [Environment]::SetEnvironmentVariable($key, $null, 'Process')
}

$app = Start-Process -FilePath $exe -WorkingDirectory $testDir -WindowStyle Hidden -PassThru -RedirectStandardError "$testDir\stderr.log"
try {
    $deadline = (Get-Date).AddSeconds(60)
    do {
        Start-Sleep -Milliseconds 500
        if ($app.HasExited) { throw "Lira se cerro al arrancar ($($app.ExitCode))" }
        if ((Get-Date) -gt $deadline) { throw 'No se pudo capturar la ventana de Lira' }
    } until ((Test-Path $env:LIRA_SNAPSHOT) -and
             (Get-Item $env:LIRA_SNAPSHOT).Length -gt 1024 -and
             (Test-Path "$testDir\Lira\library.db") -and
             (Test-Path "$testDir\registry.bin"))
    Write-Host "Ventana, biblioteca y GStreamer verificados. Captura en $env:LIRA_SNAPSHOT"
    $app.Refresh()
    if (!$app.MainWindowHandle -or [LiraWindow]::Topmost($app.MainWindowHandle) -ne $Widget.IsPresent) {
        throw 'Orden de ventana inesperado'
    }
    if ($Widget) {
        # Cerrar el widget restaura la ventana normal y su orden habitual.
        $previous = $app.MainWindowHandle
        [void]$app.CloseMainWindow()
        $deadline = (Get-Date).AddSeconds(15)
        do {
            Start-Sleep -Milliseconds 200
            $app.Refresh()
            if ($app.HasExited -or (Get-Date) -gt $deadline) {
                throw 'No se restauro la ventana principal'
            }
        } until ($app.MainWindowHandle -and $app.MainWindowHandle -ne $previous)
        if ([LiraWindow]::Topmost($app.MainWindowHandle)) { throw 'La ventana principal quedo fijada' }
        Write-Host 'Widget siempre encima y restauracion verificados'
    }
} finally {
    if (!$app.HasExited) {
        [void]$app.CloseMainWindow()
        if (!$app.WaitForExit(5000)) { $app.Kill() }
    }
    Get-Content "$testDir\stderr.log" -Tail 15
}
