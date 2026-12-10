# Installing Lumo Code on Linux from this folder

This folder holds a Lumo Code release. Installing it needs no network and no account; signing in
to use it does.

## What you need

- 64-bit Linux on an Intel/AMD (`x86_64`) or ARM (`aarch64`) processor. Check with `uname -m`.
  The builds are static, so they run on any distribution.
- `sh`, `tar` and `sha256sum`, which every distribution has.

## Install

1. Copy the whole folder to the machine, keeping the files together.
2. Open a terminal in the folder and run:

   ```sh
   sh install.sh
   ```

   It picks the build for your processor, checks it against its `.sha256` file, and puts `lumo`
   in `~/.local/bin`. To install somewhere else, set `LUMO_INSTALL_DIR`, for example
   `sudo env LUMO_INSTALL_DIR=/usr/local/bin sh install.sh` for every user on the machine.
3. If it says `~/.local/bin` isn't on your PATH, add the line it prints to your shell's profile
   (`~/.bashrc` or `~/.zshrc`) and open a new terminal.
4. Check it:

   ```sh
   lumo --version
   ```

## Get started

In a project folder, run `lumo`. Run `lumo login` to sign in with your Proton account.

## Install by hand

If you'd rather not run the script, for an Intel/AMD machine (use `aarch64` in the names for ARM):

```sh
sha256sum -c lumo-x86_64-unknown-linux-musl.tar.gz.sha256
tar -xzf lumo-x86_64-unknown-linux-musl.tar.gz
mkdir -p ~/.local/bin
install -m 755 lumo ~/.local/bin/lumo
```

`sha256sum -c` must print `OK`; if it doesn't, the file was damaged or changed on the way, so
don't install it.

## Update

When you're sent a newer folder, run `sh install.sh` in it the same way. It replaces the
installed `lumo`, and your settings and sessions stay as they are.

## Uninstall

```sh
rm ~/.local/bin/lumo
```

Your settings, sign-in and sessions are in `~/.lumo`; delete that folder too to remove them.

## If something goes wrong

- **"has no build for this machine"**: the folder doesn't have a build for your processor. Ask for
  the one `uname -m` names.
- **"checksum mismatch"**: a file was damaged while copying. Copy the folder again.
- **"can't write to …"**: pick a folder you own with `LUMO_INSTALL_DIR`, or install to a
  system folder with `sudo env LUMO_INSTALL_DIR=/usr/local/bin sh install.sh`.
- **`lumo: command not found`** after installing: the install folder isn't on your PATH yet (step 3).
