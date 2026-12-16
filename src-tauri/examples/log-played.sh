#!/bin/sh
# Possible values for "event": app-start, game-start, game-exit and command (shown in Ctrl+K).
# For game events, the launcher provides GAME_ID, GAME_NAME and GAME_FOLDER.
echo "$(date '+%Y-%m-%d %H:%M') - $GAME_NAME" >> "$(dirname "$0")/played.txt"
