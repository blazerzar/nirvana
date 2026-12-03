$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')

cargo build --release --locked -p nirvana
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$version = (cargo pkgid -p nirvana) -replace '.*[#@]', ''
$arch = switch -Wildcard ((rustc -vV) -match '^host: ') {
    '*aarch64*' { 'arm64' }
    '*x86_64*' { 'x64' }
    default { throw "no installer for $_" }
}
$target = Resolve-Path $(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' })
$bin = Join-Path $target 'release\nirvana.exe'

$iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
if (-not $iscc) {
    $iscc = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
}
if (-not (Test-Path $iscc)) {
    [Console]::Error.WriteLine('Inno Setup not found, install it with: winget install JRSoftware.InnoSetup')
    exit 1
}

& $iscc /Qp "/O$(Join-Path $target 'package')" "/DVersion=$version" "/DArch=$arch" "/DBin=$bin" 'packaging\windows\Nirvana.iss'
exit $LASTEXITCODE
