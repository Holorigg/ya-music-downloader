# Windows 2.1
The previous desktop reads %LOCALAPPDATA%/YaMusicDownloader (or MUSIC_DATA_DIR).
It persists the SQLite catalogue, OAuth device flow, settings and MP3 exports.
The Android playback model separates saved favourites from the visible archive.
Keep paths, IDs, checksums, local files and unknown settings intact.

Baseline: desktop/.venv/Scripts/python -X utf8 run_checks.py passed before migration.
Aim: run the Windows client as a native Rust process using GPUI CE and WASAPI.
Verify against an isolated profile, generated audio, offline tests and a live Windows window.
The Python source and existing portable releases remain available for rollback.
