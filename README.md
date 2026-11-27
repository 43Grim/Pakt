# Pakt

**Version 1.0.1**

A clean desktop app for your package manager, written in Rust with
[Iced](https://iced.rs). It's built around **pacman** (Arch Linux, with the
AUR), and also works with **apt**, **dnf** and **zypper**, plus **Flatpak**,
**Snap** and **AppImages** alongside them.

![Home](docs/home.png)

It's meant to work for two kinds of people:

* **Everyone:** plain-language pages (Home, Discover, Updates, Find
  software, Installed, Maintenance, History, Appearance), clear buttons,
  and a confirmation that explains what's about to happen before anything
  changes.
* **Power users:** turn on **Advanced mode** in the sidebar to get the
  exact commands, a command editor for every button,
  more package actions, and every field of package info.

## Features

The top of the sidebar is about apps: Home, Discover, Updates, Find
software, Installed. The **System** group is about keeping the computer
healthy and looking right: Maintenance, History, Pacman & mirrors,
Appearance.

| Page | What you can do |
|---|---|
| **Home** | See at a glance whether you're up to date, how many packages you have, what can be cleaned and what changed recently. A card shows anything that needs a look (config files changed by updates, the after-update check). Quick action buttons, including your own. |
| **Discover** | About 80 well-known apps in categories (Internet, Chat, Music & video, Graphics, Office, Developer tools, Games, Utilities, System). One-click install from your repos, the AUR or Flatpak, with the other option one click away. Shows what you already have. |
| **Updates** | Shows the number of updates and the old → new version of each. Big version jumps are flagged. **Update all** in one click, then a summary of what changed. |
| **Find software** | **Packages:** search the repos, AUR, Flatpak and Snap. Filter by source and status. Tick several to install them at once. **Files:** find which package owns a file (`/etc/pacman.conf`, `libssl.so`, a missing command). Filter to config files, programs or libraries, and optionally search packages you don't have (`pacman -F`). |
| **Installed** | Search as you type, filter (installed by you, dependencies, AUR, Flatpak, Snap, AppImages) and sort. **List** or **Sizes** view: the size view shows where your disk space goes and the biggest packages. **Export / import** your package list. **Add AppImage** in the AppImages view. |
| **Package details** | Tabs: **Overview** (install, remove, reinstall, your own buttons), **Dependencies** (an expandable tree of what it needs, and what needs it), **Files** (every file, with a config-files filter and open-folder buttons), **Versions** (go back to a version from your cache or the **Arch Linux Archive**, and optionally hold it there). |
| **Maintenance** | **Clean up:** unused packages, the download cache, unused Flatpak runtimes. **Config files:** every `.pacnew`/`.pacsave` with a coloured diff and Keep mine / Use new / **Merge** (opens Meld, then saves the result as admin). **Health check:** restart needed, failed services (with log and restart buttons), disk space, errors since startup, and a **check of every package file** that finds missing or damaged files and reinstalls them. Runs by itself after updates. |
| **History** | Every install, update and removal, grouped by when it happened. Searchable. |
| **Pacman & mirrors** *(Arch)* | **Rank mirrors** with reflector in one click. **pacman options** as switches: parallel downloads, multilib, colour, detailed lists, Pac-Man progress bar, and "never update" (IgnorePkg). **Fix keyring**. |
| **Appearance** | One place for GTK theme, icons, cursor (and size), font and dark mode; qt5ct/qt6ct style, colours and icons; Kvantum theme; Plasma colour scheme. Lists the theming apps you have (nwg-look, LXAppearance, qt6ct, Kvantum Manager, GNOME Tweaks, KDE System Settings…) with Open buttons, and offers to install the missing ones and popular themes. |
| **Settings** | Theme and accent, software sources (AUR, Flatpak, Snap, AppImages and their folder, prefer Flatpak), tray and notifications, the command editor *(advanced)*, and **My buttons**. |
| **Activity panel** | A live progress bar with stats for every action (stage, packages done, download size, size change, elapsed time, step X of Y), plus the full output with Cancel, Copy and Clear. |

### Sources

* **System package manager**, whichever is installed: **pacman** (Arch and derivatives), **apt** (Debian, Ubuntu, Mint), **dnf** (Fedora) or **zypper** (openSUSE). Choose it in the **Package manager** dropdown at the bottom of the sidebar (it shows in Advanced mode, or by itself when more than one is installed). It lists all four; the ones that aren't installed on your computer are greyed out.

  ![Package manager picker](docs/package-manager.png)
* **AUR** via **paru** or **yay**, if one is installed: AUR results in search, AUR updates in Updates, and installs through the helper.
* **Flatpak** and **Snap**, if installed: apps show up in search, updates, Installed and History.
* **AppImages:** Pakt keeps them in one folder (`~/Applications` by default), makes them runnable, adds them to your app menu with their icon, and removes them cleanly. Updates work if `appimageupdatetool` is installed.

Each can be turned off in Settings. **Update all** runs everything in order as one job: system packages, then AUR, Flatpak, Snap and AppImages.

### Moving to a new computer

**Installed → Export / import.** Export: tick the packages you want (everything you installed yourself is ticked), then copy the generated commands to paste in a terminal, or save a package list file. Import: paste commands or a list, or open the file. Pakt checks each package (already installed, will install, not found) and installs the missing ones in one go, from the right source.

### Staying safe and up to date

* **Arch News check:** before you update, Pakt shows Arch News you haven't read yet that's newer than your last update. These posts announce manual steps. "Update all" warns you too.
* **Restart reminder** after updates to the kernel, systemd, glibc, mesa, nvidia or microcode.
* **Tray icon** with the number of updates, and Open / Update now / Check / Quit in its menu. When you close the window, Pakt asks whether to **minimise to the tray** or **quit**, with a *Remember my choice* box. Change it any time in **Settings → General → When closing the window** (Ask, Minimise to tray, Quit). Without a tray, closing just quits.
* **Background checks** every 1, 3, 6 or 24 hours, with a **desktop notification** when new updates appear, and when a job finishes while the window is hidden.

The tray uses the StatusNotifierItem standard (KDE, XFCE, Cinnamon, waybar,
and GNOME with the AppIndicator extension). Notifications use `notify-send`
(the `libnotify` package).

Keyboard: `Ctrl+F` search, `Ctrl+L` show/hide activity, `F5` refresh, `Esc`
close a dialog, `Ctrl+W` close the window (same as the close button or your
window manager's close key), `Ctrl+Q` quit.

## Customising

### The command behind every button *(advanced mode)*

Go to **Settings → Commands**. Each built-in action, such as *Update
everything*, *Install* or *Clean package cache*, shows its command. Edit it
and it saves as you type. *Admin* decides whether it runs through `pkexec`
(your password prompt). A **Reset** button appears next to anything you've
changed.

Placeholders:

| Placeholder | Becomes |
|---|---|
| `{packages}` | all selected package names |
| `{package}` | the first selected package |
| `{keep}` | how many cache versions to keep |
| `{file}` | a package file (used by "go back to an older version") |
| `{helper}`, `{helper_flags}` | your AUR helper (paru/yay) and its no-questions flags |
| `{count}`, `{country}` | reflector settings from the System page |
| `{pakt}`, `{dir}` | Pakt itself and your AppImage folder (AppImage actions) |

Pipes, `&&` and so on work, for example
`pacman -Syu --noconfirm && flatpak update -y`.

In advanced mode the confirmation dialog also lets you edit a command for
that one run only.

### Your own buttons

Go to **Settings → My buttons** (also linked from Home). Each button has:

* a **label**
* a **command** (it can use `{package}` / `{packages}`)
* **Home** or **Package**: Home buttons go under Quick actions, and Package
  buttons appear on every package's details panel
* **Admin**: run it as root

An example is included to start you off.

### Settings file

Everything is saved to `~/.config/pakt/config.toml`, which is plain text,
so you can back it up or edit it by hand. *Settings → General → Open
folder* opens its folder.

## Download

Grab `pakt-1.0.1-x86_64-linux.tar.gz` from the
[Releases page](https://github.com/43Grim/Pakt/releases), then:

```bash
tar xf pakt-1.0.1-x86_64-linux.tar.gz
cd pakt-1.0.1-x86_64-linux
./install.sh          # installs to ~/.local, no root needed
```

That puts `pakt` in `~/.local/bin` and adds it to your app menu with its
icon. `./install.sh --uninstall` removes it again. You can also just run
`./pakt` from the folder.

It needs a 64-bit Linux system with glibc 2.39 or newer (Arch, Fedora 40+,
Ubuntu 24.04+, Debian 13+, openSUSE Tumbleweed) and `pkexec` (polkit) for
admin actions. On older systems, build from source instead.

## Building from source

### Setting up Rust on Arch

`uv` is a tool for Python, so it isn't used here. Rust's equivalent is
**rustup** (installs and updates the compiler) and **cargo** (builds,
runs and manages dependencies, like uv does for Python).

```bash
sudo pacman -S rustup pacman-contrib   # pacman-contrib gives checkupdates + paccache
# optional: flatpak, paru or yay (AUR), reflector (Pakt can install it), libnotify
rustup default stable
```

### Running it

```bash
cd ~/"Rust Projects/pakt"
cargo run --release
```

The first build takes a few minutes, because it compiles Iced. Later builds
take seconds.

#### Install it like a normal app

```bash
cargo build --release
install -Dm755 target/release/pakt ~/.local/bin/pakt
install -Dm644 assets/logo/logo.svg ~/.local/share/icons/hicolor/scalable/apps/pakt.svg
install -Dm644 assets/pakt.desktop ~/.local/share/applications/pakt.desktop
```

It then shows up in your app launcher. Make sure `~/.local/bin` is on your
`PATH`.

| Command | What it does |
|---|---|
| `cargo run --release` | Optimized build, then start the app |
| `cargo test` | Run the tests (they check the output parsers) |
| `cargo clippy` | Lint: suggestions for more idiomatic Rust |
| `cargo fmt` | Auto-format the code |
| `packaging/package.sh` | Build the release tarball into `dist/` |

## How the code is laid out

```
src/
  main.rs          app state, messages, and what each button does
  config.rs        settings + saving to config.toml
  commands.rs      fills in {packages}, {keep}, ... in command templates
  progress.rs      turns command output into a progress bar + stats
  news.rs          Arch News feed (downloaded with curl)
  tray.rs          tray icon (ksni) and notifications
  runner.rs        runs a command (via pkexec if needed), streams output
  catalog.rs       the Discover app list
  backend/
    mod.rs         the Backend trait every package source implements
    pacman.rs      pacman + AUR helper (also file lists, deps, archive)
    pacman_conf.rs read/edit /etc/pacman.conf options, keeping everything else
    apt.rs         Debian / Ubuntu
    rpm.rs         Fedora (dnf) and openSUSE (zypper)
    flatpak.rs     Flatpak
    snap.rs        Snap
    appimage.rs    AppImages, plus the `pakt appimage ...` helper commands
  features/        each area keeps its own state and messages:
    inspect.rs     details tabs: dependencies, files, versions
    filesearch.rs  Files mode of Find software
    maint.rs       config files, health check, package file check
    port.rs        export / import
    discover.rs    Discover installs
    look.rs        Appearance (GTK, Qt, Kvantum, Plasma)
  ui/
    mod.rs         window layout, sidebar, confirm dialog, activity panel
    details.rs     the package details panel and its tabs
    pages.rs       Home, Updates, Search, Installed, History, System, Settings
    extra.rs       Discover, Maintenance, Appearance, export dialog, size chart
    style.rs       colours, icons, button and card styles
assets/
  lucide.ttf       icon font (Lucide, ISC licence)
  fonts/           Geist + Geist Mono (SIL Open Font License)
  logo/            app logo (SVG + PNG sizes)
  pakt.desktop     launcher entry
packaging/
  package.sh       builds the release tarball
  install.sh       per-user installer shipped in the tarball
```

Iced follows the Elm pattern. The **state** (`App`) is drawn by **view**,
user actions produce a **Message**, and **update** changes the state in
response. To learn the code, start at `fn update` in `main.rs` and follow
one message, such as `Message::Search`.

## Adding another package manager

The UI only talks to the `Backend` trait in `src/backend/mod.rs`:

1. Create `src/backend/<name>.rs` with a struct that implements `Backend`.
   Default commands go in its `actions()` list. They're editable in
   Settings, like pacman's.
2. Write the parsers for its output. This is the real work, because every
   manager prints things differently. The optional methods (`deps`,
   `files`, `file_search`, `parse_verify`, `config_suffixes`,
   `availability`) light up the matching features when you implement them.
3. Register it in `all_backends()`.

## Things to know

* **apt, dnf, zypper and Snap** were written from their documented output formats and tested with sample output, not on real Debian/Fedora/openSUSE machines yet. Report anything that looks off.
* **Appearance** writes only files in your home folder (`~/.config/gtk-3.0/settings.ini`, `gtk-4.0`, `~/.gtkrc-2.0`, `~/.icons/default`, qt5ct/qt6ct and Kvantum configs) and gsettings, and backs each file up once as `<file>.pakt-bak`. On Plasma, System Settings owns these, so change them there.
* **Merging config files** needs Meld (or kdiff3, Kompare, Diffuse). Pakt offers to install Meld. The merged file is written with `cat`, so it keeps the original's owner and permissions, and the old version is kept as `<file>.pakt-old`.
* **Checking package files** runs as your user, so files only root can read are skipped (the result says how many).
* **Going back to an older version** can add the package to IgnorePkg so the next update doesn't undo it. Remove it from Pacman & mirrors → Never update later.
* **File search** of packages you don't have needs the file lists (`pacman -Fy`, about 50 MB). Pakt offers to download them.

* **AUR installs** run your helper with `--sudo pkexec`, so you may get more than one password prompt during a big AUR build.
* **Saving pacman options** keeps a backup at `/etc/pacman.conf.bak`, and **ranking mirrors** keeps `/etc/pacman.d/mirrorlist.bak`.
* **Progress** is estimated from pacman's text output. Steps it can't measure show a moving bar instead.
* Actions use `--noconfirm`. If pacman needs a real decision (for example
  removing a conflicting package), it picks the safe default and stops, and
  the activity panel shows why. Run that one in a terminal.
* **Cancel** works while the password prompt is open and for anything not
  running as admin. Once pacman runs as root, the app can't stop it, and
  pacman won't stop mid-transaction anyway, to protect your system.
* Without `pacman-contrib`, updates come from `pacman -Qu`, which is only as
  fresh as your last sync, and cache cleaning is turned off.

## Ideas for later

Snapshots before updating (Snapper/Timeshift) with one-click rollback,
scheduled maintenance (cache trim, orphan check, mirror ranking), and
package changelogs in the details panel.
