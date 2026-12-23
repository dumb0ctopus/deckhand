# Draws icons/icon.png and icons/icon.ico from icons/logo.svg, with the Edge that comes with Windows.
$ErrorActionPreference = 'Stop'
$icons = (Resolve-Path (Join-Path $PSScriptRoot '..\icons')).Path
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$work = Join-Path ([IO.Path]::GetTempPath()) "deckhand-icon-$PID"
New-Item -ItemType Directory $work | Out-Null
Add-Type -AssemblyName System.Drawing

function Get-LogoPng([int]$size) {
    # Edge won't open a window as small as an icon, so draw in the corner of a bigger one and crop.
    $svg = (Get-Content "$icons\logo.svg" -Raw) -replace '<svg ', "<svg width=`"$size`" height=`"$size`" style=`"display:block`" "
    Set-Content "$work\page.html" "<!doctype html><body style=`"margin:0`">$svg"
    $edgeArgs = '--headless=new', '--disable-gpu', '--hide-scrollbars', '--default-background-color=00000000', '--force-device-scale-factor=1', '--window-size=700,700',
        "--user-data-dir=`"$work\profile`"", "--screenshot=`"$work\shot.png`"", "`"$work\page.html`""
    Start-Process $edge $edgeArgs -Wait -WindowStyle Hidden
    $shot = [Drawing.Bitmap]::new("$work\shot.png")
    $crop = $shot.Clone([Drawing.Rectangle]::new(0, 0, $size, $size), 'Format32bppArgb')
    $out = [IO.MemoryStream]::new()
    $crop.Save($out, 'Png')
    $crop.Dispose(); $shot.Dispose()
    , $out.ToArray()
}

try {
    [IO.File]::WriteAllBytes("$icons\icon.png", (Get-LogoPng 512))
    $sizes = 16, 20, 24, 32, 40, 48, 64, 256
    $pngs = foreach ($s in $sizes) { , (Get-LogoPng $s) }
    $f = [IO.BinaryWriter]::new([IO.File]::Create("$icons\icon.ico"))
    $f.Write([uint16]0); $f.Write([uint16]1); $f.Write([uint16]$sizes.Count)
    $at = 6 + 16 * $sizes.Count
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $side = [byte]($sizes[$i] % 256)
        $f.Write($side); $f.Write($side); $f.Write([uint16]0); $f.Write([uint16]1); $f.Write([uint16]32)
        $f.Write([uint32]$pngs[$i].Length); $f.Write([uint32]$at)
        $at += $pngs[$i].Length
    }
    foreach ($p in $pngs) { $f.Write([byte[]]$p) }
    $f.Close()
} finally {
    Remove-Item -Recurse -Force $work
}
