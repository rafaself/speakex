CREATE TABLE gemini_pending_cleanup (
    remote_name TEXT PRIMARY KEY NOT NULL,
    retry_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
