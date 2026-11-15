#!/usr/bin/env bash
# Assigns a keyboard shortcut to "Auto-crop selected photos" in Lightroom Classic (macOS).
# This is the same mechanism as System Settings > Keyboard > App Shortcuts.
# Usage: scripts/install-shortcut.sh [shortcut]     default: ^~c  (Control+Option+C)
#   Modifier symbols: ^ = Control, ~ = Option, $ = Shift, @ = Command
# Quit Lightroom first; the shortcut is active after the next start.
set -euo pipefail
KEY="${1:-^~c}"
# Lightroom prefixes plug-in menu items with three spaces.
defaults write com.adobe.LightroomClassicCC7 NSUserKeyEquivalents -dict-add "   Auto-crop selected photos" "$KEY"
echo "Shortcut $KEY set for 'Auto-crop selected photos'. Restart Lightroom Classic."
