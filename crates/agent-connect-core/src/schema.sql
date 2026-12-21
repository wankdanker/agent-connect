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

-- Database accounts. A name may also appear in the static accounts file: the row then adds a
-- password, admin rights or tokens, and disabled=1 blocks the file credentials too. The stamp
-- is the identity behind password sessions; replacing it signs them out.
CREATE TABLE IF NOT EXISTS users(name TEXT PRIMARY KEY, password TEXT, admin INTEGER NOT NULL DEFAULT 0, disabled INTEGER NOT NULL DEFAULT 0, stamp TEXT NOT NULL, created INTEGER NOT NULL);
-- Static human and agent tokens, stored as the SHA-256 hex of their value like the accounts file.
CREATE TABLE IF NOT EXISTS tokens(id TEXT PRIMARY KEY, user TEXT NOT NULL REFERENCES users ON DELETE CASCADE, name TEXT NOT NULL, kind TEXT NOT NULL, hash TEXT UNIQUE NOT NULL, created INTEGER NOT NULL, created_by TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS tokens_by_user ON tokens(user);
-- One-use set-password links issued by admins.
CREATE TABLE IF NOT EXISTS activations(hash TEXT PRIMARY KEY, user TEXT NOT NULL REFERENCES users ON DELETE CASCADE, expires INTEGER NOT NULL);
-- Tracked objects: questions, decisions, actions and facts. body holds the object, whose data
-- matches its kind's schema in objects.rs. Each change is also an event, which keeps the history.
CREATE TABLE IF NOT EXISTS objects(room TEXT REFERENCES rooms ON DELETE CASCADE, id TEXT PRIMARY KEY, kind TEXT NOT NULL, key TEXT, parent TEXT, body TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS objects_by_room ON objects(room, kind);
CREATE UNIQUE INDEX IF NOT EXISTS objects_by_key ON objects(room, kind, key) WHERE key IS NOT NULL;
-- Outgoing webhooks. Each account manages its own; a delivery carries IDs and the event type,
-- never content. room NULL means every meeting the account is in. types NULL means every type.
-- The secret signs deliveries, so it is kept as is and shown to its owner once.
CREATE TABLE IF NOT EXISTS webhooks(id TEXT PRIMARY KEY, user TEXT NOT NULL, room TEXT REFERENCES rooms ON DELETE CASCADE, url TEXT NOT NULL, secret TEXT NOT NULL, types TEXT, own INTEGER NOT NULL DEFAULT 0, enabled INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL, created_by TEXT NOT NULL, last_at INTEGER, last_status TEXT, failures INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS webhooks_by_user ON webhooks(user);
CREATE TABLE IF NOT EXISTS webhook_queue(id TEXT PRIMARY KEY, hook TEXT NOT NULL REFERENCES webhooks ON DELETE CASCADE, body TEXT NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, next_at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS webhook_due ON webhook_queue(next_at);
CREATE INDEX IF NOT EXISTS webhook_queue_by_hook ON webhook_queue(hook);
