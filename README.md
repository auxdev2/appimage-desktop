# appimage-desktop

Add any AppImage to your application menu, with its own icon.

An AppImage is one executable file, so nothing registers it with the desktop and
it only ever starts from a file manager. `appimage-desktop` reads the name and
the icon the AppImage already carries, and writes the three things a freedesktop
desktop needs:

- the icon, into `~/.local/share/icons/hicolor/256x256/apps/`
- a wrapper script, into `~/.local/bin/` (so paths with spaces just work)
- a `.desktop` entry, into `~/.local/share/applications/`

No installation, no root, and no runtime dependencies: it is one static binary.

**Size: 372 KB for the binary, 1.1 MB as an AppImage.**

## Usage

```console
$ appimage-desktop Krita-5.2.2-x86_64.AppImage
Found 1 AppImage(s):

  /home/you/Downloads/Krita-5.2.2-x86_64.AppImage

  created /home/you/.local/share/applications/krita.desktop
```

Point it at a whole folder and it takes every AppImage inside:

```console
$ appimage-desktop ~/Downloads
```

Options:

```
-n, --dry-run    Show what would be created without writing anything
-l, --list       Only list the AppImages found
-m, --move       Move the AppImage into ~/Applications first
-h, --help       Print the help
-V, --version    Print the version
```

`--move` is the tidy way to do it: the AppImage ends up in `~/Applications`, and
the menu entry points there, so deleting the file you downloaded does not break
the launcher.

## Install

Download `appimage-desktop-x86_64.AppImage` from the releases page, then:

```sh
chmod +x appimage-desktop-x86_64.AppImage
./appimage-desktop-x86_64.AppImage --move ~/Downloads
```

Or build it from source:

```sh
cargo build --release
install -Dm755 target/release/appimage-desktop ~/.local/bin/appimage-desktop
```

## How it works

1. Runs the AppImage with `--appimage-extract` in a temporary folder. That is
   the AppImage runtime's own unpack mode, so it needs neither FUSE nor the
   desktop.
2. Reads `Name=` from the `.desktop` file the AppImage ships, so the menu entry
   uses the name the application chose for itself.
3. Picks the biggest icon it finds (`.DirIcon`, then `usr/share/icons`), copies
   it into the user's icon theme and points the entry at it.
4. Writes a two-line wrapper that `exec`s the AppImage, which keeps paths with
   spaces and quotes working.
5. Deletes the temporary folder.

If an AppImage ships no icon, the entry still works and falls back to the
generic executable icon.

## Tested on

Arch Linux and CachyOS, with Omarchy-style setups. It writes plain freedesktop
files, so any distribution with a `.desktop`-aware menu behaves the same way:
GNOME, KDE Plasma, niri, Hyprland, sway.

## License

MIT. See [LICENSE](LICENSE).
