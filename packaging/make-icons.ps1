# Rebuilds every file in packaging/icons from the icon the program draws itself:
# PNGs (macOS, Linux) and diffwright.ico (Windows). Run after changing app_icon in src/icon.rs.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Set-Location (Split-Path -Parent $PSScriptRoot)
cargo build --release
if ($LASTEXITCODE) { throw 'cargo build failed' }
$exe = Resolve-Path 'target/release/diffwright.exe'
$tmp = Join-Path ([IO.Path]::GetTempPath()) "lw-ico-$PID"
New-Item -ItemType Directory -Force $tmp | Out-Null

# "@2x" names are what the macOS icon builder needs for the 64 and 1024 pixel images
foreach ($icon in @{ "16" = 16; "32" = 32; "32@2x" = 64; "128" = 128; "256" = 256; "512" = 512; "512@2x" = 1024 }.GetEnumerator()) {
    $p = Start-Process $exe -ArgumentList '--export-icon', "`"packaging/icons/icon-$($icon.Key).png`"", $icon.Value -Wait -PassThru
    if ($p.ExitCode) { throw "icon export failed at $($icon.Key)" }
}

$images = foreach ($size in 16, 24, 32, 48, 64, 128, 256) {
    $png = Join-Path $tmp "$size.png"
    # the program is a windowed app, so wait for it explicitly
    $p = Start-Process $exe -ArgumentList '--export-icon', "`"$png`"", $size -Wait -PassThru
    if ($p.ExitCode) { throw "icon export failed at $size" }
    if ($size -eq 256) { $data = [IO.File]::ReadAllBytes($png) }
    else {
        # classic 32-bit bitmap entry: header, pixels bottom-up (BGRA), then an empty mask
        $bmp = [Drawing.Bitmap]::new($png)
        $ms = [IO.MemoryStream]::new(); $w = [IO.BinaryWriter]::new($ms)
        $w.Write([int]40); $w.Write([int]$size); $w.Write([int]($size * 2)); $w.Write([int16]1); $w.Write([int16]32)
        $w.Write([byte[]]::new(24))
        for ($y = $size - 1; $y -ge 0; $y--) { for ($x = 0; $x -lt $size; $x++) { $w.Write([int]$bmp.GetPixel($x, $y).ToArgb()) } }
        $w.Write([byte[]]::new([math]::Ceiling($size / 32) * 4 * $size))
        $bmp.Dispose(); $data = $ms.ToArray()
    }
    [pscustomobject]@{ Size = $size; Data = $data }
}

$ms = [IO.MemoryStream]::new(); $w = [IO.BinaryWriter]::new($ms)
$w.Write([int16]0); $w.Write([int16]1); $w.Write([int16]$images.Count)
$offset = 6 + 16 * $images.Count
foreach ($i in $images) {
    $side = [byte]($i.Size % 256)   # 0 means 256
    $w.Write($side); $w.Write($side); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([int16]1); $w.Write([int16]32); $w.Write([int]$i.Data.Length); $w.Write([int]$offset)
    $offset += $i.Data.Length
}
foreach ($i in $images) { $w.Write([byte[]]$i.Data) }
[IO.File]::WriteAllBytes((Join-Path (Get-Location) 'packaging/icons/diffwright.ico'), $ms.ToArray())
Remove-Item -Recurse -Force $tmp
Write-Host 'Wrote packaging/icons/diffwright.ico'
