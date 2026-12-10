# Update Lumo Code on Windows when `lumo update` can't: builds from before the repository moved
# to lumo/lumo-code still look for updates at msa/machine-learning/lumo-code. In PowerShell 5.1
# or newer:
#
#   $env:GITLAB_TOKEN = '...'   # a personal access token with read_api
#   irm -Headers @{ 'PRIVATE-TOKEN' = $env:GITLAB_TOKEN } 'https://gitlab.protontech.ch/api/v4/projects/lumo%2Flumo-code/repository/files/update.ps1/raw?ref=main' | iex
#
# or, from a checkout, `.\update.ps1`. It runs the current install.ps1 over the lumo.exe on your
# PATH, so it's replaced where it is, and after that `lumo update` works again. The latest build
# on main comes from the public Pages site, with no token. For another ref (LUMO_VERSION or
# LUMO_REF) it needs GITLAB_TOKEN, or the token `glab` is signed in with. install.ps1's other
# settings (LUMO_VERSION, LUMO_REF, LUMO_INSTALL_DIR, LUMO_DOWNLOAD_URL) work here too.
#
# Everything is inside a function, so a download cut short can't run half a script.

function Update-Lumo {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $gitlab = 'https://gitlab.protontech.ch'
    $project = 'lumo%2Flumo-code'
    $old = Get-Command lumo -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $old) {
        Write-Host "There's no lumo on your PATH, so this installs it fresh."
    } else {
        if ($old.Source -match '[\\/]\.cargo[\\/]bin[\\/]') {
            throw "$($old.Source) came from cargo; update it with ``cargo install --locked --force --git $gitlab/lumo/lumo-code.git lumo-cli``"
        }
        if ($old.Source -match '[\\/]target[\\/](debug|release)[\\/]') {
            throw "$($old.Source) is a source build; pull from $gitlab/lumo/lumo-code and rebuild"
        }
        $was = (& $old.Source --version 2>$null | Out-String).Trim()
        Write-Host "Updating $was at $($old.Source)"
        if (-not $env:LUMO_INSTALL_DIR) { $env:LUMO_INSTALL_DIR = Split-Path $old.Source }
    }

    $local = if ($PSCommandPath) { Join-Path (Split-Path $PSCommandPath) 'install.ps1' } else { $null }
    if ($local -and (Test-Path $local)) {
        & $local
        return
    }

    # The latest build on main: install.ps1 from Pages, which is public, and it takes the build
    # from there too. No token, even when there is one, since a token without access to the
    # repository would fail where Pages works.
    $version = "$env:LUMO_VERSION".TrimStart('v')
    $ref = if ($env:LUMO_REF) { $env:LUMO_REF } elseif ($version) { "v$version" } else { 'main' }
    if ($ref -eq 'main') {
        $script = Invoke-RestMethod -Uri 'https://lumo-code-8406bf.gitlab-pages.protontech.ch/install.ps1'
        Invoke-Expression $script
        return
    }

    $token = $env:GITLAB_TOKEN
    if (-not $token -and (Get-Command glab -ErrorAction SilentlyContinue)) {
        $token = (& glab config get token --host ($gitlab -replace '^https://', '') 2>$null | Out-String).Trim()
    }
    if (-not $token) {
        throw "need a GitLab token to download the update. Make one with the read_api scope at $gitlab/-/user_settings/personal_access_tokens?name=lumo-install&scopes=read_api and set `$env:GITLAB_TOKEN to it (or sign in with ``glab auth login --hostname gitlab.protontech.ch``)"
    }
    $env:GITLAB_TOKEN = $token
    $script = Invoke-RestMethod -Headers @{ 'PRIVATE-TOKEN' = $token } -Uri "$gitlab/api/v4/projects/$project/repository/files/install.ps1/raw?ref=main"
    Invoke-Expression $script
}

Update-Lumo
