# Installs the newest release of ez on Windows, into ~/.local/bin or EZ_INSTALL_DIR.
#   irm https://get-ezcode.pages.dev/install.ps1 | iex
# To update it later, run: ez update
$ErrorActionPreference = 'Stop'
$release = 'https://github.com/0xJ1nn/ezcode/releases/latest/download'

function Fail([string]$message) {
    throw "ez was not installed: $message"
}

$processor = switch ($env:PROCESSOR_ARCHITECTURE) {
    'AMD64' { 'x86_64' }
    'ARM64' { 'aarch64' }
    default { Fail "there is no build for the processor $env:PROCESSOR_ARCHITECTURE" }
}
$folder = if ($env:EZ_INSTALL_DIR) { $env:EZ_INSTALL_DIR } else { Join-Path $HOME '.local\bin' }
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$work = Join-Path $folder ('.ez-install.' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force -Path $work | Out-Null

try {
    $archive = "ez-windows-$processor.tar.gz"
    try {
        Invoke-WebRequest -UseBasicParsing -Uri "$release/SHA256SUMS" -OutFile (Join-Path $work 'SHA256SUMS')
    } catch {
        Fail "there is no release yet, or it cannot be reached. To build it from source, see https://get-ezcode.pages.dev/docs/#install"
    }
    Write-Host "Downloading $archive"
    try {
        Invoke-WebRequest -UseBasicParsing -Uri "$release/$archive" -OutFile (Join-Path $work $archive)
    } catch {
        Fail "cannot download $archive. See https://github.com/0xJ1nn/ezcode/releases"
    }
    $wanted = (Get-Content (Join-Path $work 'SHA256SUMS') | Where-Object {
        $parts = $_ -split '\s+'
        $parts.Count -ge 2 -and $parts[1].TrimStart('*') -eq $archive
    } | ForEach-Object { ($_ -split '\s+')[0] } | Select-Object -First 1)
    $stream = [IO.File]::OpenRead((Join-Path $work $archive))
    try {
        $sha = [Security.Cryptography.SHA256]::Create()
        $digest = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '')
    } finally {
        $stream.Dispose()
    }
    if (-not $wanted -or $digest.ToLowerInvariant() -ne $wanted.ToLowerInvariant()) {
        Fail "the download does not match its SHA-256 digest"
    }
    # The tar of Windows itself: the one of Git takes a path with a drive for another computer.
    & (Join-Path $env:SystemRoot 'System32\tar.exe') -xzf (Join-Path $work $archive) -C $work ez.exe
    if ($LASTEXITCODE -ne 0) { Fail "cannot unpack $archive" }
    $version = & (Join-Path $work 'ez.exe') --version
    if ($LASTEXITCODE -ne 0) { Fail "ez does not start on this system" }
    $program = Join-Path $folder 'ez.exe'
    if (Test-Path $program) {
        # Windows keeps a running program locked, but it can be renamed. `ez update` removes it later.
        Move-Item -Force $program (Join-Path $folder ('.ez-old-' + [guid]::NewGuid().ToString('N')))
        Remove-Item -Force (Join-Path $folder '.ez-old-*') -ErrorAction SilentlyContinue
    }
    Move-Item -Force (Join-Path $work 'ez.exe') $program
    Write-Host "Installed $version in $folder"
    if (($env:Path -split ';') -notcontains $folder) {
        Write-Host "Your shell does not look for programs in $folder yet. Add it to your user PATH and open a new terminal:"
        Write-Host "  [Environment]::SetEnvironmentVariable('Path', '$folder;' + [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"
    }
} finally {
    Remove-Item -Recurse -Force -Path $work -ErrorAction SilentlyContinue
}
