CREATE TABLE IF NOT EXISTS ledger (
    service TEXT, period TEXT,
    used REAL NOT NULL CHECK (typeof(used) = 'real' AND used >= 0),
    PRIMARY KEY (service, period)
);
CREATE TABLE IF NOT EXISTS talk (id INTEGER PRIMARY KEY, data TEXT NOT NULL);
