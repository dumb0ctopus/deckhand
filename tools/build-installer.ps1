# Builds the app and its installer into dist\: DeckHand.exe, which runs on its own, and DeckHand-Setup.exe.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$target = Join-Path $root 'target'
$dist = Join-Path $root 'dist'

cargo build --release --locked --manifest-path "$root\Cargo.toml" --target-dir $target
if ($LASTEXITCODE) { throw "The app didn't build." }
cargo build --release --locked --manifest-path "$root\installer\Cargo.toml" --target-dir "$target\setup"
if ($LASTEXITCODE) { throw "The installer didn't build." }

New-Item -ItemType Directory -Force $dist | Out-Null
$app = [IO.File]::ReadAllBytes("$target\release\deckhand.exe")
$setup = [IO.File]::ReadAllBytes("$target\setup\release\deckhand-setup.exe")
[IO.File]::WriteAllBytes("$dist\DeckHand.exe", $app)

# The setup file is the installer, then the app, then the app's length and a mark (see installer\src\install.rs).
$out = [IO.File]::Create("$dist\DeckHand-Setup.exe")
try {
    foreach ($part in $setup, $app, [BitConverter]::GetBytes([uint64]$app.Length), [Text.Encoding]::ASCII.GetBytes('DECKHAND')) {
        $out.Write($part, 0, $part.Length)
    }
} finally {
    $out.Close()
}
Get-ChildItem $dist -Filter *.exe | Select-Object Name, @{ n = 'MB'; e = { [math]::Round($_.Length / 1MB, 1) } }
