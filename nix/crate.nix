# Rust workspace builds via crane: dev build, tests, lints, one shared cargoArtifacts layer.
{
  pkgs,
  lib,
  craneLib,
  common,
}:

let
  inherit (common)
    pname
    version
    src
    buildInputs
    meta
    ;

  # Only the lock file and manifests: deps compile from stubs.
  depsSrc = lib.fileset.toSource {
    root = common.root;
    fileset = lib.fileset.unions (
      [
        (common.root + "/Cargo.lock")
        (common.root + "/Cargo.toml")
        (lib.fileset.maybeMissing (common.root + "/.cargo/config.toml"))
      ]
      # Per-member Cargo.toml only; a fileset emits a directory only via a file inside it.
      ++ map (m: common.root + "/crates/${m}/Cargo.toml") (builtins.attrNames workspaceMembers)
    );
  };

  workspaceMembers = lib.filterAttrs (
    n: v: v == "directory" && builtins.pathExists (common.root + "/crates/${n}/Cargo.toml")
  ) (builtins.readDir (common.root + "/crates"));

  # Without cargoArtifacts: the dep layer builds from these, so including it is circular.
  baseArgs = {
    inherit
      pname
      version
      src
      buildInputs
      ;
    # reqwest builds a client; the sandbox has no /etc/ssl.
    inherit (common.sslEnv pkgs.cacert) SSL_CERT_FILE SSL_CERT_DIR;
  };

  # "" narrows crane's default --all-targets pre-warm to lib+bins.
  cargoArtifacts = craneLib.buildDepsOnly (
    baseArgs
    // {
      src = depsSrc;
      cargoArtifacts = null;
      cargoCheckExtraArgs = "";
    }
  );

  workspaceArgs = baseArgs // {
    inherit cargoArtifacts;
  };

  # stdenv rejects null env values; crane maps mainProgram to one.
  metaNoExe = removeAttrs meta [ "mainProgram" ];

  # clippy + tests in one derivation: two checks each rebuilt the workspace (clippy's
  # artifacts are invisible to the test build).
  # mkCargoDerivation, not .overrideAttrs on cargoClippy/cargoTest: those consume their args
  # and hand back finished strings, so the override silently yields an empty checkPhase --
  # green, zero tests run.
  # --all-targets on both: only way to compile examples/replay.rs, sole cover of the emulator.
  lintAndTest = craneLib.mkCargoDerivation (
    workspaceArgs
    // {
      pnameSuffix = "-lint-and-test";
      doCheck = true;
      nativeBuildInputs = [ pkgs.clippy ];
      buildPhaseCargoCommand = "cargoWithProfile clippy --locked --all-targets -- -D warnings";
      checkPhaseCargoCommand = "cargoWithProfile test --locked --all-targets --no-fail-fast";
      meta = metaNoExe // {
        description = "Lumo Code lints (clippy) and test suite";
      };
    }
  );

in
{
  lumo = craneLib.buildPackage (
    workspaceArgs
    // {
      inherit meta;
    }
  );

  inherit lintAndTest;

  # --all is a CARGO flag (before the `--`); rustfmt rejects it in rustFmtExtraArgs.
  fmt = craneLib.cargoFmt (
    baseArgs
    // {
      cargoExtraArgs = "--all";
    }
  );
}
