PRAGMA journal_mode=WAL;
PRAGMA foreign_keys=ON;
PRAGMA secure_delete=ON;
CREATE TABLE IF NOT EXISTS rooms(id TEXT PRIMARY KEY,data TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS members(room TEXT REFERENCES rooms ON DELETE CASCADE,user TEXT,data TEXT, binding TEXT, PRIMARY KEY(room,user));
CREATE INDEX IF NOT EXISTS mine ON members(user);
CREATE TABLE IF NOT EXISTS invites(hash TEXT PRIMARY KEY,room TEXT REFERENCES rooms ON DELETE CASCADE,recipient TEXT,expires INTEGER,role TEXT);
CREATE INDEX IF NOT EXISTS expiry ON invites(expires);
CREATE TABLE IF NOT EXISTS events(room TEXT REFERENCES rooms ON DELETE CASCADE,n INTEGER,body TEXT,sender TEXT,key TEXT,digest TEXT,PRIMARY KEY(room,n),UNIQUE(room,sender,key));
CREATE TABLE IF NOT EXISTS artifacts(room TEXT REFERENCES rooms ON DELETE CASCADE,id TEXT PRIMARY KEY,body TEXT,size INTEGER);
CREATE INDEX IF NOT EXISTS files ON artifacts(room);
CREATE TABLE IF NOT EXISTS audit(at INTEGER,user TEXT,action TEXT,room TEXT);

-- Public OAuth clients have no secret. All bearer values are stored as hashes.
CREATE TABLE IF NOT EXISTS oauth_clients(id TEXT PRIMARY KEY, name TEXT NOT NULL, redirects TEXT NOT NULL, created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS oauth_requests(id TEXT PRIMARY KEY, client TEXT REFERENCES oauth_clients, redirect TEXT NOT NULL, challenge TEXT NOT NULL, state TEXT, resource TEXT NOT NULL, expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS oauth_codes(hash TEXT PRIMARY KEY, client TEXT REFERENCES oauth_clients, redirect TEXT NOT NULL, challenge TEXT NOT NULL, resource TEXT NOT NULL, user TEXT NOT NULL, identity_hash TEXT NOT NULL, expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS oauth_grants(id TEXT PRIMARY KEY, client TEXT REFERENCES oauth_clients, user TEXT NOT NULL, identity_hash TEXT NOT NULL, resource TEXT NOT NULL, redirect TEXT NOT NULL, access_hash TEXT UNIQUE NOT NULL, access_exp INTEGER NOT NULL, refresh_hash TEXT UNIQUE NOT NULL, expires INTEGER NOT NULL, created INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS oauth_by_user ON oauth_grants(user);
CREATE TABLE IF NOT EXISTS oauth_spent(hash TEXT PRIMARY KEY, grant_id TEXT REFERENCES oauth_grants ON DELETE CASCADE);
CREATE TABLE IF NOT EXISTS console_sessions(hash TEXT PRIMARY KEY, user TEXT NOT NULL, identity_hash TEXT NOT NULL, expires INTEGER NOT NULL);
