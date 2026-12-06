param(
    [string]$Version = "",
    [string]$Message = "Frissítés és verziókövetés",
    [switch]$CreateGitHubRelease
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

$env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path","User") + ";$env:USERPROFILE\.cargo\bin"

Write-Host "[1/4] Workspace tesztek futtatása..." -ForegroundColor Cyan
cargo test --workspace
if ($LASTEXITCODE -ne 0) { throw "A tesztek elbuktak!" }

Write-Host "[2/4] Release binárisok fordítása..." -ForegroundColor Cyan
cargo build --release --workspace
if ($LASTEXITCODE -ne 0) { throw "A release fordítás sikertelen!" }

Write-Host "[3/4] Git commit és push..." -ForegroundColor Cyan
git add -A
$status = git status --porcelain
if ($status) {
    git commit -m $Message
} else {
    Write-Host "Nincs új módosítás a munkakönyvtárban." -ForegroundColor Yellow
}

git push -u origin main

if ($Version -and $Version.Trim() -ne "") {
    Write-Host "[4/4] Verzió tag ($Version) létrehozása és küldése..." -ForegroundColor Cyan
    git tag -a $Version -m "$Version — $Message"
    git push origin $Version
    if ($CreateGitHubRelease) {
        gh release create $Version target\release\nexus-server.exe target\release\nexus-client.exe --title "MES $Version" --notes $Message
    }
}

Write-Host "Kész! A kód és verziókövetés naprakész a GitHub-on." -ForegroundColor Green
