#!/usr/bin/env bash
set -euo pipefail

# Configure Alt+Space as the global shortcut for ducklingAI Bar on KDE Plasma 6 (Wayland/X11)
# and remove KRunner's default Alt+Space binding to prevent shortcut conflicts.

if ! command -v kwriteconfig6 >/dev/null 2>&1; then
    echo "kwriteconfig6 not found. Please bind Alt+Space to 'ducklingai-bar --toggle' in your desktop settings."
    exit 0
fi

# 1. Free Alt+Space from KRunner if present (keep Alt+F2 / Search key)
kwriteconfig6 --file kglobalshortcutsrc --group services --group org.kde.krunner.desktop --key _launch "Alt+F2\tSearch,Alt+Space\tAlt+F2\tSearch,KRunner" || true

# 2. Bind Alt+Space to ducklingai-bar.desktop
kwriteconfig6 --file kglobalshortcutsrc --group services --group ducklingai-bar.desktop --key _launch "Alt+Space,none,ducklingAI Bar"

# 3. Reload KGlobalAccel if running
if command -v qdbus6 >/dev/null 2>&1; then
    qdbus6 org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel.blockGlobalShortcuts false >/dev/null 2>&1 || true
fi

echo "ducklingAI Bar global shortcut (Alt+Space) configured."
