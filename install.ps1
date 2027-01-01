# Puts `nihilo` on a computer with Windows, for the person who runs this and without rights of an administrator:
#
#     irm https://raw.githubusercontent.com/h5box/nihilo/main/install.ps1 | iex
#
# It takes the archive from the releases of the project, holds it against its sum, unpacks it, and adds its directory to the PATH of this person.
# Again, it replaces what it put there. Settings, as variables of the environment:
#
#     NIHILO_VERSION   a version, such as 0.1.0; without it the newest
#     NIHILO_INTO      where the program and its licences go; without it %LOCALAPPDATA%\Programs\nihilo
#     NIHILO_FROM      a directory with the archive and SHA256SUMS, in place of the releases

& {
    $ErrorActionPreference = 'Stop'
    # Windows PowerShell 5.1 shows its bar at the cost of most of the speed, and asks for an older TLS than GitHub takes.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    if (-not [Environment]::Is64BitOperatingSystem) { throw 'nihilo needs a Windows of 64 bits' }
    $name = 'nihilo-x86_64-pc-windows-msvc'
    $into = if ($env:NIHILO_INTO) { $env:NIHILO_INTO } else { Join-Path $env:LOCALAPPDATA 'Programs\nihilo' }
    $releases = 'https://github.com/h5box/nihilo/releases'
    $releases = if ($env:NIHILO_VERSION) { "$releases/download/v" + $env:NIHILO_VERSION.TrimStart('v') } else { "$releases/latest/download" }

    $work = Join-Path ([IO.Path]::GetTempPath()) ('nihilo-' + [Guid]::NewGuid())
    New-Item -ItemType Directory $work | Out-Null
    try {
        foreach ($file in "$name.zip", 'SHA256SUMS') {
            if ($env:NIHILO_FROM) {
                Copy-Item (Join-Path $env:NIHILO_FROM $file) $work
            } else {
                Invoke-WebRequest -UseBasicParsing "$releases/$file" -OutFile (Join-Path $work $file)
            }
        }
        $wanted = Get-Content (Join-Path $work 'SHA256SUMS') | Where-Object { $_ -match "^([0-9a-f]{64}) [ *]$([regex]::Escape($name))\.zip$" } | ForEach-Object { $Matches[1] }
        if (-not $wanted) { throw "SHA256SUMS does not name $name.zip" }
        $found = (Get-FileHash -Algorithm SHA256 (Join-Path $work "$name.zip")).Hash
        if ($found -ne $wanted) { throw "$name.zip is not the file that SHA256SUMS names" }

        Expand-Archive (Join-Path $work "$name.zip") $work
        $version = & (Join-Path $work "$name\nihilo.exe") --version
        if ($LASTEXITCODE -ne 0) { throw 'the program does not run on this system' }
        New-Item -ItemType Directory -Force $into | Out-Null
        Copy-Item -Force (Join-Path $work "$name\*") $into
        Write-Host "$version lies in $into"
    } finally {
        Remove-Item -Recurse -Force $work
    }

    # By way of the registry: what stands there as %USERPROFILE% has to stay so.
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    $path = $key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if (($path -split ';') -notcontains $into) {
        $kind = if ($path) { $key.GetValueKind('Path') } else { 'ExpandString' }
        $key.SetValue('Path', (@($path -split ';' | Where-Object { $_ }) + $into) -join ';', $kind)
        # Setting a variable, any, tells the programs that are open.
        $any = 'NIHILO_' + [Guid]::NewGuid().ToString('N')
        [Environment]::SetEnvironmentVariable($any, '1', 'User')
        [Environment]::SetEnvironmentVariable($any, $null, 'User')
        Write-Host 'It stands in your PATH now: every window that is opened from now on finds it.'
    }
    $key.Close()
    if (($env:Path -split ';') -notcontains $into) { $env:Path += ";$into" }

    if (-not $env:NIHILO_CLANG -and -not (Test-Path (Join-Path $env:ProgramFiles 'LLVM\bin\clang.exe')) -and -not (Get-Command clang -ErrorAction SilentlyContinue)) {
        Write-Host ''
        Write-Host 'It compiles firmware and simulator with clang, which is not here yet:'
        Write-Host '    winget install LLVM.LLVM'
    }
    Write-Host ''
    Write-Host 'Begin with a device that works:'
    Write-Host '    nihilo init monitor --from sentinel'
    Write-Host '    nihilo -C monitor dev'
}
