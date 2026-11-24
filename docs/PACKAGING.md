# Packaging Vantera

## Linux (standalone)

`packaging/linux/build.sh` builds the release program and puts these in `dist/`:

- `vantera-<version>-linux-<arch>.tar.gz`: the program, icons (32–512 px), a `.desktop` entry, the
  `.oljson` file type, `install.sh` / `uninstall.sh` (to `~/.local`, or `/usr/local` with sudo)
  and a README. It also runs straight from the unpacked folder.
- `vantera_<version>_<arch>.deb`, when `dpkg-deb` is installed.
- an AppImage, when `appimagetool` is installed.

The program links only against libc. Graphics (OpenGL/Vulkan), X11/Wayland and xkbcommon are
loaded at run time. Open and save dialogs use xdg-desktop-portal.

Tested on Debian 13, x86_64:
- the tarball was installed into a scratch prefix and removed again;
- `desktop-file-validate` passes;
- the `.deb` metadata was checked.

## macOS

`packaging/macos/build.sh` must run on a Mac with rustup and the Xcode command line tools. It:

- builds for Apple silicon and Intel and joins them with `lipo` (`ARCHS=aarch64` builds Apple
  silicon only);
- writes `Vantera.app` with an Info.plist (minimum macOS 11, `.oljson` document type) and an
  `.icns` that the program draws itself (`--write-icon`);
- signs the app ad hoc, or with `SIGN_ID`;
- makes `Vantera-<version>.dmg`.

Mac behaviour in the code:
- settings live in `~/Library/Application Support/Vantera`;
- menus show ⌘ shortcuts;
- Set Column Values is ⌃Q, because ⌘Q quits Mac apps;
- the `-psn_` argument Finder adds is ignored.

Limits:
- Only `cargo check` for `aarch64-apple-darwin` and `x86_64-apple-darwin` was run here: the
  Mac build compiles. It was not linked, bundled or run on a Mac, because there is no macOS SDK
  on the Linux build machine.
- Double-clicking an `.oljson` in Finder starts Vantera but does not yet open the file, because
  macOS sends it as an Apple event and the window library does not pass that on. Use
  File ▸ Open or drop the file onto the window.
- An ad-hoc-signed app is not notarized. On other Macs it must be opened once with
  right-click ▸ Open.
