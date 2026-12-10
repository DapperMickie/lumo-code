# Release artifacts: static musl binary, tarball, deb and rpm from nix/packaging/nfpm.json.
# Parameterized by target triple: the x86_64 host cross-builds every musl target
# (rustc/gcc wrappers and musl libc substitute from cache.nixos.org -- verified, no
# local toolchain compiles), so aarch64 needs no arm64 hardware or binfmt.
{
  pkgs,
  lib,
  nixpkgs,
  common,
  craneLib,
}:

let
  inherit (common)
    pname
    version
    src
    longDescription
    ;

  # Both registries, in one tree: config.toml at the root plus one symlink per registry.
  craneVendor = craneLib.vendorCargoDeps {
    inherit src;
    cargoLock = common.lockFile;
  };

  # The nixpkgs revision the checks use, pointed at the given musl target: releases and
  # checks share one crate graph, only the target moves.
  pkgsFor =
    triple:
    import nixpkgs {
      localSystem = pkgs.stdenv.hostPlatform.system;
      crossSystem.config = triple;
    };

  # One artifact set per target triple. debArch/rpmArch travel with the triple they name:
  # they are per-target facts, not per-host.
  forTarget =
    cargoTriple:
    let
      pkgsMusl = pkgsFor cargoTriple;
      # Keyed by TRIPLE, unlike common.nix's host-keyed tables.
      byTriple = what: table: table.${cargoTriple} or (throw "${what} is not defined for target ${cargoTriple}");
      debArch = byTriple "Debian architecture" {
        x86_64-unknown-linux-musl = "amd64";
        aarch64-unknown-linux-musl = "arm64";
      };
      rpmArch = byTriple "RPM architecture" {
        x86_64-unknown-linux-musl = "x86_64";
        aarch64-unknown-linux-musl = "aarch64";
      };
    in
    rec {
      lumoMusl = pkgsMusl.rustPlatform.buildRustPackage {
        inherit pname version src;
        # crane's config.toml names each registry by absolute store path, so cargoDeps' copy
        # of the tree would still point at the original; postUnpack places the config in the
        # source instead. cargoVendorDir is relative (the hook realpath()s it), and
        # craneVendor must be a real input: an interpolated "${craneVendor}" is an unrealized
        # .drv whose glob matches nothing.
        cargoVendorDir = "proton-vendor";
        nativeBuildInputs = [ craneVendor ];

        postUnpack = ''
          # Keep $HOME inside the build tree. Nix pins it to /homeless-shelter, which a phase
          # that writes there materializes on an unsandboxed host -- and the next derivation
          # then dies on the purity check.
          mkdir -p "$sourceRoot/home-for-build"
          export HOME="$sourceRoot/home-for-build"
          mkdir -p $sourceRoot/proton-vendor/.cargo
          cp ${craneVendor}/config.toml $sourceRoot/proton-vendor/.cargo/config.toml
          # Fail here rather than as an opaque "failed to load source" much later.
          test -s $sourceRoot/proton-vendor/.cargo/config.toml
        '';

        buildType = "release";
        # crt-static makes it distributable: without it the binary keeps a /nix/store
        # interpreter and only runs on NixOS. Static-PIE asymmetry is a target-spec fact:
        # x86_64-musl links static-pie (spec default), aarch64-musl hardcodes
        # `-static -no-pie` ahead of user RUSTFLAGS, which gcc 16 will not let a later
        # -Wl,-pie undo -- so the releases differ in ASLR hardening and cannot be
        # converged without a patched target spec. Both remain fully static (no
        # PT_INTERP, no DT_NEEDED). The remap keeps the store path out of file!()
        # expansions and panic locations in the vendored crates.
        RUSTFLAGS = "-C target-feature=+crt-static -C strip=symbols --remap-path-prefix=${craneVendor}=/vendor";

        # The suite is covered by lintAndTest; repeating it would double release time.
        doCheck = false;

        meta = common.meta // {
          # Nix SYSTEM strings of the cross targets, not the triples: the meta validator
          # compares against hostPlatform.system (= "x86_64-linux", "aarch64-linux"), and
          # "aarch64-linux" is what the cross import reports for aarch64-musl.
          platforms = [
            "x86_64-linux"
            "aarch64-linux"
          ];
        };
      };

      # install.sh extracts to $tmp/lumo, so the binary is top-level.
      lumoRoot = pkgs.runCommand "lumo-${version}-root" { } ''
        mkdir -p $out
        cp ${lumoMusl}/bin/lumo $out/lumo
        chmod 0755 $out/lumo
        # Full GPL-3 text: a file that only names the license isn't the terms.
        cp ${../LICENSE} $out/LICENSE
      '';

      # Derivation carries the version; the ARCHIVE keeps the triple: `lumo update` builds that
      # name from its compile-time target (update.rs archive_name), `dist` checks one per target.
      # Published contract -- do not rename.
      tarball =
        pkgs.runCommand "lumo-${version}-${cargoTriple}-dist"
          {
            nativeBuildInputs = [
              pkgs.gnutar
              pkgs.gzip
            ];
          }
          ''
            mkdir -p $out
            tar -czf "$out/lumo-${cargoTriple}.tar.gz" -C ${lumoRoot} lumo
            (cd $out && sha256sum "lumo-${cargoTriple}.tar.gz" >"lumo-${cargoTriple}.tar.gz.sha256")
          '';

      # deps: break a lumo FEATURE, not the install. By function, not line (offsets rot):
      #   git  hunts, commit stamping, origin remote, plugin install
      #   tar  `lumo privacy download-model` unpacks ONNX Runtime
      runtimeDeps = [
        "git"
        "tar"
      ];

      # suggests, not recommends (deb installs Recommends by default): a notification daemon
      # and X11 libs in headless installs otherwise. Clipboard omitted -- OSC 52 fallback.
      softDeps = [
        "libnotify"
        "xdg-utils"
      ];

      # writeText, not the repo path (a plain path hashes the whole sourceInfo; nfpm rejects it);
      # strips '#' lines from the shipped copy.
      notice = pkgs.writeText "lumo-README.packaging" (
        lib.concatStringsSep "\n" (
          lib.filter (l: !(lib.hasPrefix "#" l)) (
            lib.splitString "\n" (builtins.readFile ./packaging/README.packaging)
          )
        )
      );

      # toJSON supplies the quoting: @NOTICE@/@DESCRIPTION@ stay unquoted in the template (none
      # may appear in prose). Modes decimal (493=0755): nfpm rejects "0755" strings.
      manifest =
        arch:
        pkgs.replaceVars ./packaging/nfpm.json {
          VERSION = version;
          ARCH = arch;
          DEPENDS = builtins.toJSON runtimeDeps;
          SUGGESTS = builtins.toJSON softDeps;
          NOTICE = builtins.toJSON (toString notice);
          DESCRIPTION = builtins.toJSON (lib.removeSuffix "\n" longDescription);
        };

      # nfpm resolves contents relative to the read-only manifest dir, so payload is symlinked
      # in. $out is a file; its name is the published name.
      buildPackage =
        {
          format,
          arch,
          fileName,
        }:
        pkgs.runCommand fileName { nativeBuildInputs = [ pkgs.nfpm ]; } ''
          work=$(mktemp -d)
          ln -s ${lumoRoot} "$work/root"
          cp ${manifest arch} "$work/nfpm.json"
          cd "$work"
          nfpm package --config nfpm.json --packager ${format} --target built
          mv built $out
        '';

      deb = buildPackage {
        format = "deb";
        arch = debArch;
        fileName = "lumo_${version}-1_${debArch}.deb";
      };

      rpm = buildPackage {
        format = "rpm";
        arch = rpmArch;
        fileName = "lumo-${version}-1.${rpmArch}.rpm";
      };
    };

  # The release targets, keyed by triple. x86_64 must exist wherever the flake exposes
  # releases; aarch64 is the cross-build from the same host.
  targets = {
    "x86_64-unknown-linux-musl" = forTarget "x86_64-unknown-linux-musl";
    "aarch64-unknown-linux-musl" = forTarget "aarch64-unknown-linux-musl";
  };
in
{
  inherit targets forTarget craneVendor;
}
