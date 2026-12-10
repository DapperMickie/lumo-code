# Pages site: site/build.py over the kb and a few parsed sources.
# From common.src, not a narrow fileset: build.py reads more than docs/kb (parsed
# sources under crates/), so narrow only after it takes explicit input paths.
{
  pkgs,
  common,
}:

pkgs.runCommand "lumo-site-${common.version}" { } ''
  ${pkgs.python3Minimal}/bin/python3 ${common.src}/site/build.py $out
''
