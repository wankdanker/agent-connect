#!/bin/sh
set -euC
umask 077
token(){ openssl rand -hex 32; }
printf '{"alice":{"human":"%s","agent":"%s"},"bob":{"human":"%s","agent":"%s"}}\n' "$(token)" "$(token)" "$(token)" "$(token)" > accounts.json
echo "Keep accounts.json private. Distribute each credential separately."
sed -E 's/([a-f0-9]{64})/\n\1\n/g' accounts.json | while IFS= read -r line; do
 if [ "${#line}" -eq 64 ]; then printf %s "$line" | openssl dgst -sha256 -r | cut -d' ' -f1 | tr -d '\n'
 else printf %s "$line"; fi
done > accounts.sha256
chmod 644 accounts.sha256
