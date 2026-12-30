#!/bin/bash
# GITTOR installer for macOS
set -e
command -v brew >/dev/null || /bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
for b in /opt/homebrew/bin/brew /usr/local/bin/brew; do [ -x $b ] && eval "$($b shellenv)"; done
brew install git sevenzip aria2
tmp=$(mktemp)
curl -fL "https://github.com/vishweshmasurkar/gittor/releases/latest/download/gittor-macos-$(uname -m)" -o "$tmp"
sudo mkdir -p /usr/local/bin && sudo install -m 755 "$tmp" /usr/local/bin/gittor
echo "GITTOR installed."
