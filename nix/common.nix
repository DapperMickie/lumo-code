# Version, source fileset, naming tables, metadata. Subtraction-based src: every file
# below ships the whole tree minus these, shared by all targets.
{
  lib,
  pkgs,
  system,
  root,
}:

rec {
  inherit
    system
    root
    ;

  # Virtual workspace: crane cannot find a version itself.
  pname = "lumo";
  version = (fromTOML (builtins.readFile (root + "/Cargo.toml"))).workspace.package.version;

  lockFile = root + "/Cargo.lock"; # cross build cannot reuse the in-tree source

  # Subtract, not allowlist: include_str! pulls kb articles and dashboard assets into the
  # binaries. Everything subtracted is content the build never reads.
  src = lib.fileset.toSource {
    root = root;
    fileset = lib.fileset.difference root (
      lib.fileset.unions [
        (lib.fileset.maybeMissing (root + "/target"))
        (lib.fileset.maybeMissing (root + "/.git"))
        (lib.fileset.maybeMissing (root + "/.idea"))
        (lib.fileset.maybeMissing (root + "/.lumo"))
        (lib.fileset.maybeMissing (root + "/videos"))
        (lib.fileset.maybeMissing (root + "/docs/video"))
        (lib.fileset.maybeMissing (root + "/docs/SPEC.md"))
        (root + "/docs/img")
        (lib.fileset.maybeMissing (root + "/site/public/images"))
        (lib.fileset.maybeMissing (root + "/site/public/data.js"))
        (lib.fileset.maybeMissing (root + "/site/public/page.js"))
        (lib.fileset.maybeMissing (root + "/site/public/index.html"))
      ]
    );
  };

  # git: called from several call sites, declared by the packages, needed by test fixtures.
  buildInputs = [ pkgs.git ];

  # Parallelism is not set here: stdenv would take the host's nproc, wrong in a CI
  # container. CI passes --option cores, which is why nothing below sets NIX_BUILD_CORES.

  sslEnv = caCert: {
    SSL_CERT_FILE = "${caCert}/etc/ssl/certs/ca-certificates.crt";
    SSL_CERT_DIR = "${caCert}/etc/ssl/certs";
  };

  meta = {
    description = "Privacy-first coding agent for Proton Lumo";
    homepage = "https://gitlab.protontech.ch/lumo/lumo-code";
    license = lib.licenses.gpl3Plus;
    mainProgram = "lumo";
    platforms = lib.platforms.unix;
  };

  # Flush-left: Nix multiline strings carry their indentation into the output.
  longDescription = lib.concatStringsSep "\n" [
    "Lumo Code is an AI coding agent for the terminal. It runs a coding"
    "loop over your repository with file, shell and search tools, keeps"
    "Proton account authentication in the OS credential store, and can"
    "watch a repository in the background with alerts."
  ];

  # Arch-to-filename mapping lives in packaging.nix, keyed by target triple:
  # deb/rpm arch are per-target facts, not per-host.
}
