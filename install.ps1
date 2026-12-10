# Install Lumo Code on Windows from its published releases, which need no account or token, in
# PowerShell 5.1 or newer:
#
#   irm https://lumo.protondownload.com/code/latest/install.ps1 | iex
#
# Or, from a checkout, `.\install.ps1`. $env:LUMO_VERSION = '0.2.0' installs that release
# instead, as does https://lumo.protondownload.com/code/0.2.0/install.ps1.
#
# To try a branch's build before it's released, $env:LUMO_REF takes it from GitLab's CI
# (LUMO_REF=main from the Pages site), which needs a GitLab personal access token with read_api,
# or `glab` signed in.
#
# Environment:
#   LUMO_DOWNLOAD_URL  base URL holding the release files (default: $releases below)
#   GITLAB_TOKEN       GitLab token with read_api, for LUMO_REF's CI builds (default: glab's)
#   LUMO_VERSION       release to install, e.g. 0.2.0 (default: the latest release)
#   LUMO_REF           branch or tag whose CI builds to install, instead of a release
#   LUMO_INSTALL_DIR   where to put lumo.exe (default: where the lumo.exe on your PATH is, if
#                      this script installed it, or %LOCALAPPDATA%\Programs\lumo)
#
# Everything is inside a function, so a download cut short can't run half a script.

function Install-Lumo {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $gitlab = 'https://gitlab.protontech.ch'
    $project = 'lumo%2Flumo-code'
    # The latest build on main, for LUMO_REF=main: the `pages` job puts it in the site's download/.
    $pages = 'https://lumo-code-8406bf.gitlab-pages.protontech.ch/download'
    # Where releases are published, each version under <version>/ and the newest also under
    # latest/.
    $releases = 'https://lumo.protondownload.com/code'
    # The release this copy belongs to, which it installs unless LUMO_VERSION says otherwise, so
    # <version>/install.ps1 installs that version. CI fills it in in a release's copies; empty,
    # as here and on GitHub, the script installs latest/.
    $release = ''
    # While it is set, a plain install (no LUMO_DOWNLOAD_URL or LUMO_REF) says Lumo Code is coming
    # soon instead of looking for a release that is not there. Set it to $false, here and in
    # install.sh, when the first release is published.
    $comingSoon = $false
    # The brand cat as in the start screen, two pixels to a character cell, then the news. The
    # cat only on a console that takes colour codes; plain words otherwise.
    function Show-ComingSoon {
        $e = [char]27
        $colour = $Host.UI.SupportsVirtualTerminal -and -not [Console]::IsOutputRedirected -and -not $env:NO_COLOR
        Write-Host ''
        if ($colour) {
            $rows = @(
            '........................',
            '..oo.............oo.....',
            '.obbo...........obbo....',
            '.obbbo.........obbbo....',
            '.obsbbo.......obbsbo....',
            '.obssbbooooooobbssbo....',
            '.obbbbbbbbbbbbbbbbbo....',
            '.obbwwwwbbbbbwwwwbbo....',
            'obbwoowwwbbbwoowwwbbo...',
            'obbwoowwwbbbwoowwwbbo...',
            'obbwoowwwbbbwoowwwbbo...',
            'obbbwwwwbbbbbwwwwbbbo...',
            'obbbbbbbbbobbbbbbbbbo...',
            'obbbbbbbbbbbbbbbbbbbo...',
            '.osbbbbbbbbbbbbbbbso....',
            '..oobbbbbbbbbbbbboo.....',
            '....ooooooooooooo.......',
            '.....obbbgygbbbo........',
            '.....obbbyoybbbo........',
            '....obbbbgygbbbbo.......',
            '....obbbbbbbbbbbo...oo..',
            '....obbbbbbbbbbbo..obbo.',
            '...obbbbbbbbbbbbbo.obbo.',
            '...obbbbbbbbbbbbbo.obbo.',
            '...obbbbbbbbbbbbbo..obbo',
            '..ossbbbbbbbbbbbssooobbo',
            '..ossobbbobobbbossobbbbo',
            '..ossobbbobobbbossobbbo.',
            '..ossobbbobobbbossooooo.',
            '..ossobbbobobbbosso.....',
            '...ooosbsososbsoooo.....',
            '.....ooooo.ooooo........'
            )
            $pal = @{ o = 27, 19, 64; b = 109, 75, 255; s = 74, 45, 197; w = 253, 253, 253; y = 251, 219, 106; g = 238, 182, 63 }
            $up = [string][char]0x2580
            $down = [string][char]0x2584
            $sgr = { param($layer, $c) $p = $pal[[string]$c]; "${e}[${layer};2;$($p[0]);$($p[1]);$($p[2])m" }
            $reset = "${e}[0m"
            $art = for ($y = 0; $y -lt $rows.Count; $y += 2) {
                $line = '  '
                for ($x = 0; $x -lt $rows[$y].Length; $x++) {
                    $t = [string]$rows[$y][$x]
                    $b = [string]$rows[$y + 1][$x]
                    if ($t -eq '.' -and $b -eq '.') { $line += ' ' }
                    elseif ($b -eq '.') { $line += (& $sgr 38 $t) + $up + $reset }
                    elseif ($t -eq '.') { $line += (& $sgr 38 $b) + $down + $reset }
                    elseif ($t -eq $b) { $line += (& $sgr 48 $t) + ' ' + $reset }
                    else { $line += (& $sgr 38 $t) + (& $sgr 48 $b) + $up + $reset }
                }
                $line
            }
            # The half blocks are not in the legacy code pages, so print them as UTF-8.
            $was = [Console]::OutputEncoding
            try {
                [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
                $art | ForEach-Object { Write-Host $_ }
            } catch {
            } finally {
                [Console]::OutputEncoding = $was
            }
            Write-Host ''
        }
        Write-Host '  Lumo Code is coming soon.'
        Write-Host ''
        Write-Host "  Lumo is still cat-napping, and we'd hate to wake it before it's purr-fectly ready."
        Write-Host '  Nothing to install just yet. Check back soon!'
        Write-Host ''
    }

    # Windows on Arm runs the x64 build under emulation.
    $target = 'x86_64-pc-windows-msvc'
    $version = "$env:LUMO_VERSION".TrimStart('v')
    $headers = @{}
    $hint = 'has that version been released?'
    $ref = if ($env:LUMO_REF) { $env:LUMO_REF } elseif ($version) { "v$version" } else { 'main' }
    if ($env:LUMO_DOWNLOAD_URL) {
        $base = $env:LUMO_DOWNLOAD_URL.TrimEnd('/')
        $url = { param($name) "$base/$name" }
        $from = $base
    } elseif (-not $env:LUMO_REF) {
        # A release, for everyone: no token is used even when there is one. Only a ref means
        # GitLab, below.
        if ($comingSoon) {
            Show-ComingSoon
            return
        }
        if (-not $version) { $version = $release }
        $from = $releases.TrimEnd('/') + '/' + $(if ($version) { $version } else { 'latest' })
        $url = { param($name) "$from/$name" }
    } elseif ($ref -eq 'main') {
        # LUMO_REF=main: the latest build on main, the copy published on Pages, which is public.
        $url = { param($name) "$pages/$name" }
        $from = $pages
    } else {
        $token = $env:GITLAB_TOKEN
        if (-not $token -and (Get-Command glab -ErrorAction SilentlyContinue)) {
            $token = (& glab config get token --host ($gitlab -replace '^https://', '') 2>$null | Out-String).Trim()
        }
        if (-not $token) {
            throw "need a GitLab token to download the CI builds. Make one with the read_api scope at $gitlab/-/user_settings/personal_access_tokens?name=lumo-install&scopes=read_api and set `$env:GITLAB_TOKEN to it (or sign in with ``glab auth login --hostname gitlab.protontech.ch``)"
        }
        $headers['PRIVATE-TOKEN'] = $token
        $url = { param($name) "$gitlab/api/v4/projects/$project/jobs/artifacts/$ref/raw/dist/${name}?job=dist" }
        $from = "the $ref builds on $gitlab"
        $hint = 'is the token right, and has a dist job finished there?'
    }
    # Replace the lumo.exe on PATH, unless cargo or a source build put it there.
    $found = Get-Command lumo -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    $existing = if ($found -and $found.Source -notmatch '[\\/](\.cargo[\\/]bin|target[\\/](debug|release))[\\/]') { Split-Path $found.Source } else { $null }
    $dir = if ($env:LUMO_INSTALL_DIR) { $env:LUMO_INSTALL_DIR } elseif ($existing) { $existing } else { Join-Path $env:LOCALAPPDATA 'Programs\lumo' }
    $before = if (Test-Path (Join-Path $dir 'lumo.exe')) { (& (Join-Path $dir 'lumo.exe') --version 2>$null | Out-String).Trim() } else { '' }
    $asset = "lumo-$target.zip"

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("lumo-install-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        $shown = if ($version) { $version } else { '(latest)' }
        Write-Host "Downloading Lumo Code $shown for $target from $from..."
        $zip = Join-Path $tmp $asset
        try {
            Invoke-WebRequest -UseBasicParsing -Headers $headers -Uri (& $url $asset) -OutFile $zip
        } catch {
            throw "couldn't download $asset from $from (${hint}): $_"
        }
        Invoke-WebRequest -UseBasicParsing -Headers $headers -Uri (& $url "$asset.sha256") -OutFile "$zip.sha256"

        $want = ((Get-Content "$zip.sha256" -Raw).Trim() -split '\s+')[0].ToLower()
        $got = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
        if ($want -ne $got) { throw "checksum mismatch for $asset (expected $want, got $got)" }

        Expand-Archive -Path $zip -DestinationPath $tmp -Force
        $new = Join-Path $tmp 'lumo.exe'
        if (-not (Test-Path $new)) { throw 'the archive has no lumo.exe' }
        # The .sha256 sits on the same host as the archive, so it only catches a broken download.
        # What the host can't forge is Proton's Authenticode signature on the binary.
        $sig = Get-AuthenticodeSignature -FilePath $new
        if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'Proton AG') {
            throw "the downloaded lumo.exe isn't signed by Proton AG ($($sig.Status)); nothing was installed"
        }

        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $exe = Join-Path $dir 'lumo.exe'
        $old = Join-Path $dir 'lumo.old.exe'
        Remove-Item $old -Force -ErrorAction SilentlyContinue
        # A running lumo.exe can be renamed but not overwritten.
        if (Test-Path $exe) { Move-Item $exe $old -Force }
        Move-Item $new $exe -Force

        $installed = & $exe --version
        Write-Host ""
        if ($before) { Write-Host "Updated $before to $installed in $exe" } else { Write-Host "Installed $installed to $exe" }

        $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
        $parts = @($userPath -split ';' | Where-Object { $_ })
        if ($parts -notcontains $dir) {
            [Environment]::SetEnvironmentVariable('Path', (($parts + $dir) -join ';'), 'User')
            $env:Path = "$env:Path;$dir"
            Write-Host "Added $dir to your PATH; open a new terminal for other windows to see it."
        }
        Write-Host ""
        Write-Host 'Get started: run `lumo` in a project, and `lumo login` to use your Proton account.'
        Write-Host 'The shell tool uses Git Bash when Git for Windows is installed, PowerShell otherwise.'
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }
}

Install-Lumo
