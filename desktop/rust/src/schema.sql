PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY,value TEXT);
CREATE TABLE IF NOT EXISTS tracks(id TEXT PRIMARY KEY,position INTEGER,title TEXT,artist TEXT,album TEXT,year TEXT,
        duration_ms INTEGER,available INTEGER,status TEXT DEFAULT 'pending',path TEXT,size INTEGER,sha256 TEXT,bitrate INTEGER,error TEXT, cover_uri TEXT, cover_status TEXT DEFAULT 'pending', cover_error TEXT, cover_new_sha TEXT, cover_new_size INTEGER, liked INTEGER DEFAULT 1, archive_hidden INTEGER NOT NULL DEFAULT 0, lyrics_available INTEGER, lyrics_sync INTEGER, lyrics_status TEXT DEFAULT 'pending', lyrics_error TEXT, lyrics_format TEXT, lyrics_new_sha TEXT, lyrics_new_size INTEGER, download_new_sha TEXT, download_new_size INTEGER, download_new_bitrate INTEGER);
