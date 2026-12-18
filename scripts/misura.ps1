# Misura dimensione, avvio a freddo e RAM dell'eseguibile Anonimizza.
# Uso: powershell -ExecutionPolicy Bypass -File scripts\misura.ps1
# Limiti AGENTS.md: avvio <= 1,5 s su HDD, installer <= 10 MB, RAM di picco <= 300 MB.

$ErrorActionPreference = "Continue"
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root "eseguibile\anonimizza.exe"
if (-not (Test-Path $exe)) {
    Write-Host "Eseguibile non trovato: $exe"
    Write-Host "Compila con cargo build --release e copia l'exe in eseguibile\anonimizza.exe"
    exit 1
}
$sizeMb = [math]::Round((Get-Item $exe).Length / 1MB, 2)
Write-Host ("DIMENSIONE ESEGUIBILE: {0} MB (installer <= 10 MB dopo la compressione Inno)" -f $sizeMb)

$sw = [System.Diagnostics.Stopwatch]::StartNew()
$proc = Start-Process -FilePath $exe -PassThru
$ready = $false
while ($sw.Elapsed.TotalSeconds -lt 10) {
    Start-Sleep -Milliseconds 50
    $proc.Refresh()
    if ($proc.HasExited) { break }
    if ($proc.MainWindowHandle -ne 0) { $ready = $true; break }
}
$sw.Stop()
Write-Host ("AVVIO: {0} s, finestra pronta: {1} (limite 1,5 s su HDD)" -f [math]::Round($sw.Elapsed.TotalSeconds, 2), $ready)
if (-not $proc.HasExited) {
    Start-Sleep -Milliseconds 700
    $proc.Refresh()
    Write-Host ("RAM A FINESTRA APERTA: {0} MB" -f [math]::Round($proc.WorkingSet64 / 1MB, 1))
    $proc.CloseMainWindow() | Out-Null
    Start-Sleep -Milliseconds 500
    if (-not $proc.HasExited) { $proc.Kill() }
}
Write-Host "RAM di picco su PDF da 200 pagine: cargo test --release --test perf -- --ignored --nocapture"
Write-Host "Fatto."
