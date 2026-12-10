{
  description = "Lumo Code - AI coding agent";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    crane.url = "github:ipetkov/crane/v0.23.4";
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
      crane,
    }:
    # nixpkgs-unstable dropped x86_64-darwin, so don't advertise it
    flake-utils.lib.eachSystem [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ] (
      system:
      let
        pkgs = import nixpkgs { inherit system; };
        inherit (pkgs) lib;

        # Version, source fileset, naming tables, metadata.
        common = import ./nix/common.nix {
          inherit
            lib
            pkgs
            system
            ;
          root = ./.;
        };

        # Dev builds, tests and lints, sharing one crane dependency layer.
        craneBase = crane.mkLib pkgs;

        # Supplies the dl url only: the dl template lives in the registry's config.json, which
        # registryFromSparse would realize at evaluation time -- that fails in runner pods.
        # .cargo/config.toml's [registries.proton] names the same index as protonIndexBase.
        protonIndexBase = "https://rust.gitlab-pages.protontech.ch/shared/registry";
        craneLib = craneBase.appendCrateRegistries [
          (craneBase.registryFromDownloadUrl {
            registryPrefix = "sparse+";
            dl = "${protonIndexBase}/downloads/{crate}@{version}.crate";
            indexUrl = "${protonIndexBase}/index/";
          })
        ];

        crate = import ./nix/crate.nix {
          inherit
            pkgs
            lib
            common
            craneLib
            ;
        };

        site = import ./nix/site.nix { inherit pkgs common; };

        # Gated to x86_64-linux below; the host cross-builds BOTH musl targets.
        release = import ./nix/packaging.nix {
          inherit
            pkgs
            lib
            nixpkgs
            common
            craneLib
            ;
        };
      in
      {
        # In checks and packages on purpose: one derivation, validated and published.
        checks = {
          inherit (crate)
            fmt
            lintAndTest
            ;
          inherit site;
        };

        packages = {
          default = crate.lumo;
          lumo = crate.lumo;
          inherit site;
        }
        // lib.optionalAttrs (system == "x86_64-linux") {
          # The x86_64-linux host cross-builds both musl targets (packaging.nix), so
          # all releases come from this gate; aarch64 hosts get dev builds and checks.
          # x86_64 releases (plain names, as before)...
          inherit (release.targets."x86_64-unknown-linux-musl")
            lumoMusl
            tarball
            deb
            rpm
            ;
          # ...and the aarch64 tarball, cross-built from this same host.
          tarball-aarch64 = release.targets."aarch64-unknown-linux-musl".tarball;
          lumoMusl-aarch64 = release.targets."aarch64-unknown-linux-musl".lumoMusl;
        };

        apps.lumo =
          flake-utils.lib.mkApp {
            drv = crate.lumo;
            exePath = "/bin/${crate.lumo.meta.mainProgram}";
          }
          // {
            meta = crate.lumo.meta;
          };

        devShells.default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            rustc
            rustfmt
            clippy
            rust-analyzer
            # onig_sys probes pkg-config before falling back to its bundled copy.
            pkg-config
            oniguruma
          ];
          RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
          inputsFrom = [ crate.lumo ];
        };
      }) // {
        overlays.default = final: prev: {
          lumo = self.packages.${final.stdenv.hostPlatform.system}.lumo;
        };
      };
}
