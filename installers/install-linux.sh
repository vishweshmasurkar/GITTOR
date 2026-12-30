#!/bin/sh
# GITTOR installer for Linux: fetches dependencies and the prebuilt binary.
set -e
SUDO=""; [ "$(id -u)" = 0 ] || SUDO=sudo
if command -v apt-get >/dev/null; then $SUDO apt-get update; $SUDO apt-get install -y git p7zip-full aria2 curl
elif command -v dnf >/dev/null; then $SUDO dnf install -y git p7zip p7zip-plugins aria2 curl
elif command -v pacman >/dev/null; then $SUDO pacman -S --needed --noconfirm git 7zip aria2 curl
elif command -v zypper >/dev/null; then $SUDO zypper install -y git 7zip aria2 curl
elif command -v apk >/dev/null; then $SUDO apk add git 7zip aria2 curl
else echo "Please install git, 7-Zip, aria2 and curl, then run this again."; command -v git aria2c curl >/dev/null || exit 1
fi
tmp=$(mktemp)
curl -fL "https://github.com/vishweshmasurkar/gittor/releases/latest/download/gittor-linux-$(uname -m)" -o "$tmp"
$SUDO install -m 755 "$tmp" /usr/local/bin/gittor
rm "$tmp"; echo "GITTOR installed."
