# Pakt 1.0.0

The first release of Pakt, a clean desktop app for your package manager.

**Download** `pakt-1.0.0-x86_64-linux.tar.gz`, extract it and run `./install.sh` (installs to `~/.local`, no root needed).

## What's in it

* **Home, Updates, Find software, Installed:** update everything in one click, search the repos, AUR, Flatpak and Snap, filter and sort what's installed, and see where your disk space goes.
* **Discover:** about 80 well-known apps in categories, one click to install.
* **Package details:** dependency tree, file list, and going back to an older version (with an optional hold).
* **Maintenance:** cleanup, `.pacnew`/`.pacsave` review with diff and merge, health check, and a full package integrity check.
* **History**, **Pacman & mirrors** (reflector ranking, pacman.conf switches, keyring fix), and **Appearance** (GTK, Qt, Kvantum, Plasma, cursors and fonts in one place).
* **Export / import** your package list to move to a new computer.
* **Sources:** pacman (with paru/yay for the AUR), apt, dnf and zypper, plus Flatpak, Snap and AppImages.
* Tray icon with update notifications, live progress for every action, and **Advanced mode** with exact commands, a command editor and your own buttons.

## Requirements

64-bit Linux with glibc 2.39 or newer, and polkit (`pkexec`) for admin actions. pacman is the most tested; apt, dnf and zypper support is new.
