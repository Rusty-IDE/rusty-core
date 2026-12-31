-- Everything the core keeps for one project. Times are UTC texts of equal length, so they can be compared.
--
-- Rows of `entries`, `events`, `compactions` and `deleted_chats` are only ever added, and `id` only grows. A copy in
-- another database can so ask for everything after the last `id` it has. `chats`, `runs` and `pins` are small enough to be
-- compared as a whole.

CREATE TABLE chats (
    conversation TEXT PRIMARY KEY,
    parent       TEXT,                        -- the chat that started it, for a sub-agent
    title        TEXT,                        -- the beginning of the first message
    messages     INTEGER NOT NULL DEFAULT 0,  -- how many the user sent
    last_used    TEXT,
    app_settings TEXT,                        -- JSON of the app, never read by the core
    list_pinned  INTEGER NOT NULL DEFAULT 0    -- pinned in the chat list
) STRICT;

CREATE TABLE entries (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation TEXT    NOT NULL,
    number       INTEGER NOT NULL,            -- 1, 2, 3 in each chat
    at           TEXT    NOT NULL,
    run          TEXT,                        -- NULL in a converted chat
    format       INTEGER NOT NULL,
    kind         TEXT    NOT NULL,            -- such as User or ToolResult
    data         TEXT    NOT NULL,            -- JSON
    UNIQUE (conversation, number)
) STRICT;

CREATE TABLE compactions (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation TEXT    NOT NULL,
    at           TEXT    NOT NULL,
    format       INTEGER NOT NULL,
    data         TEXT    NOT NULL
) STRICT;
CREATE INDEX compactions_of_chat ON compactions (conversation);

CREATE TABLE pins (
    conversation TEXT    NOT NULL,
    entry        INTEGER NOT NULL,
    PRIMARY KEY (conversation, entry)
) STRICT, WITHOUT ROWID;

-- One row for each run, worked out from its events, so that questions such as "what did it cost" are easy to ask.
CREATE TABLE runs (
    run             TEXT PRIMARY KEY,
    conversation    TEXT NOT NULL,
    model           TEXT,                     -- provider/model
    started         TEXT NOT NULL,
    ended           TEXT,
    outcome         TEXT,                     -- such as Completed or Failed; NULL while it works
    model_calls     INTEGER NOT NULL DEFAULT 0,  -- without those that chose a model or shortened the chat
    input_tokens    INTEGER NOT NULL DEFAULT 0,
    cached_tokens   INTEGER NOT NULL DEFAULT 0,
    output_tokens   INTEGER NOT NULL DEFAULT 0,
    cost_millionths INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX runs_of_chat ON runs (conversation);

CREATE TABLE events (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    run      TEXT    NOT NULL,
    sequence INTEGER NOT NULL,                -- 1, 2, 3 in each run
    at       TEXT    NOT NULL,
    format   INTEGER NOT NULL,
    kind     TEXT    NOT NULL,                -- such as ModelReplied
    data     TEXT    NOT NULL,                -- JSON
    UNIQUE (run, sequence)
) STRICT;

CREATE TABLE leases (
    conversation TEXT PRIMARY KEY,
    run          TEXT NOT NULL,
    expires      TEXT NOT NULL
) STRICT;

-- A copy must delete these chats too.
CREATE TABLE deleted_chats (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation TEXT NOT NULL,
    at           TEXT NOT NULL
) STRICT;
