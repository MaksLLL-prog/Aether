#!/usr/bin/env bash
# Установка системных зависимостей для сборки Aether на Linux.
set -euo pipefail

if command -v apt-get >/dev/null; then
  sudo apt-get update
  sudo apt-get install -y build-essential curl wget file pkg-config libssl-dev \
    libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev
elif command -v dnf >/dev/null; then
  sudo dnf install -y webkit2gtk4.1-devel gtk3-devel openssl-devel librsvg2-devel libxdo-devel \
    libappindicator-gtk3-devel file curl wget gcc gcc-c++ make pkgconf-pkg-config
elif command -v pacman >/dev/null; then
  sudo pacman -S --needed --noconfirm webkit2gtk-4.1 gtk3 base-devel curl wget file openssl \
    librsvg xdotool libappindicator-gtk3
else
  echo "Неизвестный дистрибутив: поставьте webkit2gtk-4.1, gtk3, openssl, librsvg вручную." >&2
fi

if ! command -v cargo >/dev/null; then
  echo "Rust не найден — ставлю через rustup…"
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  . "$HOME/.cargo/env"
fi

command -v node >/dev/null || echo "⚠ Нужен Node.js 20+ (https://nodejs.org или через nvm)."
echo "Готово. Дальше: npm install && npm run tauri dev"
