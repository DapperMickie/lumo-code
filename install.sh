#!/bin/sh
# Install Lumo Code from its published releases, which need no account or token:
#
#   curl -fsSL https://lumo.protondownload.com/code/latest/install.sh | sh
#
# Or, from a checkout, `sh install.sh`. LUMO_VERSION=0.2.0 installs that release instead, as does
# https://lumo.protondownload.com/code/0.2.0/install.sh.
#
# From a folder holding a release (the `dist` job's files, copied to someone), `sh install.sh` in
# that folder installs the build in it for this machine, and needs no network.
#
# To try a branch's build before it's released, LUMO_REF=<branch> takes it from GitLab's CI
# (LUMO_REF=main from the Pages site), which needs a GitLab personal access token with read_api,
# or `glab` signed in. With no token, LUMO_CODE_SSH=1 clones the repository over SSH and builds it
# here, so an SSH key is enough. Needs a Rust toolchain (1.88 or newer) and takes several minutes.
#
# Environment:
#   LUMO_DOWNLOAD_URL  base URL or folder holding the release files (default: this script's
#                      folder when it holds them, else RELEASES below)
#   GITLAB_TOKEN       GitLab token with read_api, for LUMO_REF's CI builds (default: glab's)
#   LUMO_CODE_SSH      1/true/yes to clone REPO_SSH and build from source instead of downloading
#                      the CI builds, which needs no token (default: off)
#   LUMO_VERSION       release to install, e.g. 0.2.0 (default: the latest release)
#   LUMO_REF           branch or tag whose CI builds to install, instead of a release
#   LUMO_INSTALL_DIR   where to put `lumo` (default: where the `lumo` on your PATH is, if this
#                      script installed it, or ~/.local/bin)
#
# Everything is inside main, so a download cut short can't run half a script.

set -eu

GITLAB="https://gitlab.protontech.ch"
PROJECT="lumo%2Flumo-code"
REPO_SSH="git@gitlab.protontech.ch:lumo/lumo-code.git"
# The latest build on main, for LUMO_REF=main: the `pages` job puts it in the site's download/.
# Other refs' CI builds are at $GITLAB/api/v4/projects/$PROJECT/jobs/artifacts/<ref>/raw/dist.
PAGES="https://lumo-code-8406bf.gitlab-pages.protontech.ch/download"
# Where releases are published, each version under <version>/ and the newest also under latest/.
RELEASES="https://lumo.protondownload.com/code"
# The release this copy belongs to, which it installs unless LUMO_VERSION says otherwise, so
# <version>/install.sh installs that version. CI fills it in in a release's copies; empty, as
# here and on GitHub, the script installs latest/.
RELEASE=""
# While it is set, a plain install (no folder, LUMO_DOWNLOAD_URL, LUMO_REF or LUMO_CODE_SSH) says
# Lumo Code is coming soon instead of looking for a release that is not there. Empty it, here and
# in install.ps1, when the first release is published.
COMING_SOON=""

say() { printf '%s\n' "$*" >&2; }
fail() { say "error: $*"; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }

gitlab_token() {
    if [ -n "${GITLAB_TOKEN:-}" ]; then
        printf '%s' "$GITLAB_TOKEN"
    elif has glab; then
        glab config get token --host "${GITLAB#https://}" 2>/dev/null || true
    fi
}

# Whether to clone REPO_SSH and build from source instead of downloading the CI builds:
# LUMO_CODE_SSH on, and git present to do it with.
use_ssh() {
    case "${LUMO_CODE_SSH:-}" in
        1 | true | TRUE | True | yes | YES | on | ON) has git ;;
        *) return 1 ;;
    esac
}

# ssh_build REF TMPDIR: clones REPO_SSH at REF over SSH into TMPDIR and builds `lumo` there, so
# it needs an SSH key rather than a GitLab token. Shallow and single-ref, since only one commit
# is wanted. Puts the binary at $TMPDIR/lumo and the short SHA at $TMPDIR/COMMIT.
ssh_build() {
    repo="$TMP_REPO/repo"
    dest="$2"
    GIT_TERMINAL_PROMPT=0 git init --quiet "$repo" >/dev/null 2>&1 || return 1
    git -C "$repo" remote add origin "$REPO_SSH" >/dev/null 2>&1 || return 1
    # A ref is a branch or a tag, and git refuses a fetch of a ref it doesn't know, so try both.
    GIT_TERMINAL_PROMPT=0 git -C "$repo" fetch --quiet --depth 1 --no-tags origin "refs/heads/$1" ||
        GIT_TERMINAL_PROMPT=0 git -C "$repo" fetch --quiet --depth 1 --no-tags origin "refs/tags/$1" ||
        return 1
    git -C "$repo" checkout --quiet --force --detach FETCH_HEAD >/dev/null 2>&1 || return 1
    git -C "$repo" rev-parse --short HEAD >"$dest/COMMIT" || return 1
    say "Building from $1 ($(cat "$dest/COMMIT"))... cargo needs a few minutes the first time."
    (cd "$repo" && cargo build --release --locked -p lumo-cli) || return 1
    bin=$(find "$repo/target" -maxdepth 3 -type f -name lumo -path '*/release/*' | head -1)
    [ -n "$bin" ] || return 1
    cp "$bin" "$dest/lumo"
}

# The brand cat as in the start screen, then the news. Colour only on a terminal that can show
# it; 24-bit where COLORTERM says so, else the 256-colour cube. Two pixels to a cell with half
# blocks, drawn as in crates/lumo-tui/src/splash.rs: a cell with both halves coloured is a lower
# block on the upper colour, never an upper block, which Terminal.app draws a little low.
coming_soon() {
    say ""
    if [ -t 2 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-dumb}" != dumb ]; then
        case "${COLORTERM:-}" in truecolor | 24bit) tc=1 ;; *) tc=0 ;; esac
        awk -v tc="$tc" '
            function rgb(c) {
                if (c == "o") return "27 19 64"
                if (c == "b") return "109 75 255"
                if (c == "s") return "74 45 197"
                if (c == "w") return "253 253 253"
                if (c == "y") return "251 219 106"
                if (c == "g") return "238 182 63"
                return ""
            }
            # The nearest of the cube'"'"'s six levels: 0, 95, 135, 175, 215, 255.
            function level(v) { return v < 48 ? 0 : v < 115 ? 1 : int((v - 35) / 40) }
            function sgr(layer, c,    p, n) {
                split(rgb(c), p, " ")
                if (tc) return sprintf("%c[%d;2;%d;%d;%dm", 27, layer, p[1], p[2], p[3])
                n = 16 + 36 * level(p[1]) + 6 * level(p[2]) + level(p[3])
                return sprintf("%c[%d;5;%dm", 27, layer, n)
            }
            { row[NR] = $0 }
            END {
                reset = sprintf("%c[0m", 27)
                for (y = 1; y < NR; y += 2) {
                    line = "  "
                    for (x = 1; x <= length(row[y]); x++) {
                        t = substr(row[y], x, 1); b = substr(row[y + 1], x, 1)
                        if (t == "." && b == ".") line = line " "
                        else if (b == ".") line = line sgr(38, t) "\342\226\200" reset
                        else if (t == ".") line = line sgr(38, b) "\342\226\204" reset
                        else if (t == b) line = line sgr(48, t) " " reset
                        else line = line sgr(38, b) sgr(48, t) "\342\226\204" reset
                    }
                    printf "%s\n", line
                }
            }
        ' >&2 <<'CAT'
........................
..oo.............oo.....
.obbo...........obbo....
.obbbo.........obbbo....
.obsbbo.......obbsbo....
.obssbbooooooobbssbo....
.obbbbbbbbbbbbbbbbbo....
.obbwwwwbbbbbwwwwbbo....
obbwoowwwbbbwoowwwbbo...
obbwoowwwbbbwoowwwbbo...
obbwoowwwbbbwoowwwbbo...
obbbwwwwbbbbbwwwwbbbo...
obbbbbbbbbobbbbbbbbbo...
obbbbbbbbbbbbbbbbbbbo...
.osbbbbbbbbbbbbbbbso....
..oobbbbbbbbbbbbboo.....
....ooooooooooooo.......
.....obbbgygbbbo........
.....obbbyoybbbo........
....obbbbgygbbbbo.......
....obbbbbbbbbbbo...oo..
....obbbbbbbbbbbo..obbo.
...obbbbbbbbbbbbbo.obbo.
...obbbbbbbbbbbbbo.obbo.
...obbbbbbbbbbbbbo..obbo
..ossbbbbbbbbbbbssooobbo
..ossobbbobobbbossobbbbo
..ossobbbobobbbossobbbo.
..ossobbbobobbbossooooo.
..ossobbbobobbbosso.....
...ooosbsososbsoooo.....
.....ooooo.ooooo........
CAT
        say ""
    fi
    say "  Lumo Code is coming soon."
    say ""
    say "  Lumo is still cat-napping, and we'd hate to wake it before it's purr-fectly ready."
    say "  Nothing to install just yet. Check back soon!"
    say ""
}

target() {
    os=$(uname -s)
    arch=$(uname -m)
    case "$os" in
        Darwin)
            # A shell under Rosetta reports x86_64 on Apple silicon; the native build is better.
            if [ "$arch" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; then
                arch=arm64
            fi
            case "$arch" in
                arm64 | aarch64) echo aarch64-apple-darwin ;;
                x86_64) echo x86_64-apple-darwin ;;
                *) fail "no build for macOS on $arch" ;;
            esac
            ;;
        Linux)
            case "$arch" in
                x86_64 | amd64) echo x86_64-unknown-linux-musl ;;
                aarch64 | arm64) echo aarch64-unknown-linux-musl ;;
                *) fail "no build for Linux on $arch" ;;
            esac
            ;;
        MINGW* | MSYS* | CYGWIN*) fail "on Windows, run install.ps1 in PowerShell instead (see the README)" ;;
        *) fail "no build for $os" ;;
    esac
}

# The folder of the `lumo` on PATH, if it's one this script would have installed (not Homebrew's,
# cargo's, a source build's, or the distro package's), so an update replaces it instead of adding
# a second one.
existing_dir() {
    p=$(command -v lumo 2>/dev/null) || return 0
    case "$p" in /*) ;; *) return 0 ;; esac
    real=$(readlink -f "$p" 2>/dev/null) || real=$p
    case "${real:-$p}" in
        */Cellar/* | */homebrew/* | *linuxbrew/* | */.cargo/bin/* | */target/debug/* | */target/release/*) return 0 ;;
        # The packages' destination, plus usrmerge's /bin (resolved by readlink above).
        # Falling through installs to ~/.local/bin instead; as root the rename would succeed.
        /usr/bin/* | /bin/*)
            say "$real belongs to the system package manager; upgrade it with \`apt-get install --only-upgrade lumo\` or \`dnf upgrade lumo\`, or set LUMO_INSTALL_DIR to install a separate copy."
            return 0 ;;
    esac
    dirname "${real:-$p}"
}

# fetch URL FILE: with the GitLab token when there is one. A folder's files are copied.
fetch() {
    case "$1" in
        /*) cp "$1" "$2"; return ;;
        file://*) cp "${1#file://}" "$2"; return ;;
    esac
    if has curl; then
        if [ -n "$token" ]; then
            curl -fsSL --retry 3 -H "PRIVATE-TOKEN: $token" -o "$2" "$1"
        else
            curl -fsSL --retry 3 -o "$2" "$1"
        fi
    elif has wget; then
        if [ -n "$token" ]; then
            wget -q --header="PRIVATE-TOKEN: $token" -O "$2" "$1"
        else
            wget -q -O "$2" "$1"
        fi
    else
        fail "need curl or wget"
    fi
}

# The Ed25519 key that signs each release's release.txt (scripts/sign-release.sh); the same key is
# built into lumo, which checks every `lumo update` against it.
RELEASE_PUBLIC_KEY='-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAMNuQBt3lplOuLjQdGUxvpaNRtXuUTF6HNeZA8OYJp90=
-----END PUBLIC KEY-----'

# Whether this machine can check an Ed25519 signature: OpenSSL 3 can, macOS's LibreSSL can't.
can_verify() {
    has openssl || return 1
    openssl pkeyutl -help 2>&1 | grep -q rawin || return 1
    printf '%s\n' "$RELEASE_PUBLIC_KEY" >"$tmp/release.pub"
    openssl pkey -pubin -in "$tmp/release.pub" -noout >/dev/null 2>&1
}

# The SHA-256 the signed release.txt gives for $asset, or fail. Where the signature can't be
# checked here, fall back to the .sha256 beside the archive, which only catches a broken download.
expected_sha256() {
    if fetch "$(url release.txt)" "$tmp/release.txt" 2>/dev/null &&
        fetch "$(url release.txt.sig)" "$tmp/release.txt.sig" 2>/dev/null; then
        if can_verify; then
            openssl pkeyutl -verify -pubin -inkey "$tmp/release.pub" -rawin \
                -in "$tmp/release.txt" -sigfile "$tmp/release.txt.sig" >/dev/null 2>&1 ||
                fail "release.txt from $from isn't signed with the Lumo Code release key; nothing was installed"
            [ "$(sed -n 1p "$tmp/release.txt")" = "lumo-code release v1" ] ||
                fail "release.txt from $from isn't a Lumo Code release manifest"
            want=$(awk -v a="$asset" '$2 == a { print $1 }' "$tmp/release.txt")
            [ -n "$want" ] || fail "the signed release.txt lists no $asset"
            : >"$tmp/release.verified"
            printf '%s' "$want" | tr 'A-F' 'a-f'
            return
        fi
        say "warning: no OpenSSL 3 here to check the release signature; checking the checksum only"
    else
        say "warning: $from has no signed release.txt; checking the checksum only"
    fi
    fetch "$(url "$asset.sha256")" "$tmp/$asset.sha256" || fail "couldn't download the checksum"
    cut -d' ' -f1 <"$tmp/$asset.sha256" | tr 'A-F' 'a-f'
}

sha256() {
    if has sha256sum; then
        sha256sum "$1" | cut -d' ' -f1
    elif has shasum; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        fail "need sha256sum or shasum to check the download"
    fi
}

main() {
    version=${LUMO_VERSION:-}
    version=${version#v}
    token=""
    ssh=false
    asset=""
    # Run as a file from a folder holding a release: install from it. Not when piped to sh, where
    # $0 is the shell's name (sh, bash, /bin/sh) and the current folder is anyone's: a file there
    # named after the shell would pass [ -f "$0" ]. So $0 must name this script, install.sh.
    if [ -z "${LUMO_DOWNLOAD_URL:-}" ] && [ "${0##*/}" = install.sh ] && [ -f "$0" ]; then
        here=$(cd "$(dirname "$0")" && pwd)
        if ls "$here"/lumo-*.tar.gz >/dev/null 2>&1; then
            target=$(target)
            [ -f "$here/lumo-$target.tar.gz" ] ||
                fail "$here has no build for this machine ($target), only: $(cd "$here" && echo lumo-*.tar.gz)"
            LUMO_DOWNLOAD_URL=$here
            [ -n "$version" ] || version=$(cat "$here/VERSION" 2>/dev/null || true)
        fi
    fi
    if [ -n "$version" ]; then
        ref=${LUMO_REF:-v$version}
    else
        ref=${LUMO_REF:-main}
    fi
    hint="has that version been released?"
    if [ -n "${LUMO_DOWNLOAD_URL:-}" ]; then
        target=$(target)
        url() { printf '%s/%s' "${LUMO_DOWNLOAD_URL%/}" "$1"; }
        from=${LUMO_DOWNLOAD_URL%/}
        asset="lumo-$target.tar.gz"
    elif [ -z "${LUMO_REF:-}" ] && ! use_ssh; then
        # A release, for everyone: no token is used even when there is one. Only a ref or SSH
        # means GitLab, below.
        if [ -n "$COMING_SOON" ]; then
            coming_soon
            exit 1
        fi
        target=$(target)
        version=${version:-$RELEASE}
        from=${RELEASES%/}/${version:-latest}
        url() { printf '%s/%s' "$from" "$1"; }
        asset="lumo-$target.tar.gz"
    elif [ "$ref" = main ] && ! use_ssh; then
        # LUMO_REF=main: the latest build on main, the copy published on Pages, which is public.
        target=$(target)
        url() { printf '%s/%s' "$PAGES" "$1"; }
        from=$PAGES
        asset="lumo-$target.tar.gz"
    else
        token=$(gitlab_token)
        if [ -n "$token" ]; then
            target=$(target)
            url() { printf '%s/api/v4/projects/%s/jobs/artifacts/%s/raw/dist/%s?job=dist' "$GITLAB" "$PROJECT" "$ref" "$1"; }
            from="the $ref builds on $GITLAB"
            hint="is the token right, and has a dist job finished there?"
            asset="lumo-$target.tar.gz"
        elif use_ssh; then
            # No token, SSH asked for: build $ref from REPO_SSH here, with your key. The host's
            # own toolchain does the work, so there's no target triple to match.
            has cargo ||
                fail "building from the repository needs a Rust toolchain, 1.88 or newer. Install one with \
\`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh\`, or set GITLAB_TOKEN (read_api) \
to take a CI build instead."
            ssh=true
            from="$REPO_SSH ($ref) over SSH"
        else
            fail "need a GitLab token to download the CI builds. Make one with the read_api scope \
at $GITLAB/-/user_settings/personal_access_tokens?name=lumo-install&scopes=read_api and set \
GITLAB_TOKEN to it (or sign in with \`glab auth login --hostname ${GITLAB#https://}\`). Or, with an \
SSH key for the repository, set LUMO_CODE_SSH=1 to build from $REPO_SSH over SSH."
        fi
    fi
    dir=${LUMO_INSTALL_DIR:-$(existing_dir)}
    dir=${dir:-$HOME/.local/bin}
    before=""
    [ -x "$dir/lumo" ] && before=$("$dir/lumo" --version 2>/dev/null || true)

    tmp=$(mktemp -d 2>/dev/null || mktemp -d -t lumo)
    TMP_REPO=$tmp/ssh
    trap 'rm -rf "$tmp"' EXIT INT TERM

    if $ssh; then
        say "Getting Lumo Code ${version:-($ref)} from ${from}..."
        ssh_build "$ref" "$tmp" ||
            fail "couldn't build $ref from $REPO_SSH over SSH. Is your key allowed there, and is the \
build above free of errors? To use a GitLab token instead, unset LUMO_CODE_SSH and set GITLAB_TOKEN \
(or sign in with glab)."
        chmod 755 "$tmp/lumo"
    else
        case "$from" in
            /* | file://*) verb=Installing ;;
            *) verb=Downloading ;;
        esac
        say "$verb Lumo Code ${version:-(latest)} for ${target} from ${from}..."
        fetch "$(url "$asset")" "$tmp/$asset" ||
            fail "couldn't download $asset from $from ($hint)"
        want=$(expected_sha256) || exit 1
        got=$(sha256 "$tmp/$asset" | tr 'A-F' 'a-f')
        [ "$want" = "$got" ] || fail "checksum mismatch for $asset (expected $want, got $got)"

        tar -xzf "$tmp/$asset" -C "$tmp"
        [ -f "$tmp/lumo" ] || fail "the archive has no lumo binary"
        chmod 755 "$tmp/lumo"
        # Without a checked release signature, a Mac can still check Proton's Developer ID
        # signature on the binary itself, which the download host can't forge.
        if [ ! -f "$tmp/release.verified" ] && [ "$(uname -s)" = Darwin ]; then
            codesign --verify --strict \
                -R='anchor apple generic and certificate leaf[subject.OU] = "2SB5Z68H26"' \
                "$tmp/lumo" 2>/dev/null ||
                fail "the downloaded lumo isn't signed by Proton AG; nothing was installed"
        fi
    fi

    mkdir -p "$dir" 2>/dev/null && [ -w "$dir" ] ||
        fail "can't write to $dir; set LUMO_INSTALL_DIR to a folder you can write to"
    # Rename into place, so a running lumo keeps working and the swap is atomic.
    mv -f "$tmp/lumo" "$dir/lumo.new"
    mv -f "$dir/lumo.new" "$dir/lumo"

    installed=$("$dir/lumo" --version 2>/dev/null || echo lumo)
    say ""
    if [ -n "$before" ]; then
        say "Updated $before to $installed in $dir/lumo"
    else
        say "Installed $installed to $dir/lumo"
    fi

    case ":$PATH:" in
        *":$dir:"*) ;;
        *)
            case "${SHELL:-}" in
                */zsh) rc="~/.zshrc" line="export PATH=\"$dir:\$PATH\"" ;;
                */bash) rc="~/.bashrc" line="export PATH=\"$dir:\$PATH\"" ;;
                */fish) rc="~/.config/fish/config.fish" line="fish_add_path $dir" ;;
                *) rc="your shell's profile" line="export PATH=\"$dir:\$PATH\"" ;;
            esac
            say ""
            say "$dir isn't on your PATH. Add this line to $rc, then open a new terminal:"
            say ""
            say "  $line"
            ;;
    esac
    say ""
    say "Get started: run \`lumo\` in a project, and \`lumo login\` to use your Proton account."
}

main "$@"
