@echo off
rem Possible values for "event": app-start, game-start, game-exit and command (shown in Ctrl+K).
rem For game events, the launcher provides GAME_ID, GAME_NAME and GAME_FOLDER.
chcp 65001 >nul
>>"%~dp0played.txt" echo %DATE% %TIME% - %GAME_NAME%
