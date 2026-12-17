#!/bin/sh
# Run once in the private directory where the operator will keep account secrets.
set -euC
umask 077
for file in accounts.json accounts.sha256; do
    if [ -e "$file" ] || [ -L "$file" ]; then
        echo "Refusing to overwrite $file" >&2
        exit 1
    fi
done

token() { openssl rand -hex 32; }
digest() {
    result=$(printf '%s' "$1" | openssl dgst -sha256 -r)
    printf '%s' "${result%% *}"
}
accounts() {
    printf '{"alice":{"human":"%s","agent":"%s"},"bob":{"human":"%s","agent":"%s"}}\n' "$1" "$2" "$3" "$4"
}

alice_human=$(token)
alice_agent=$(token)
bob_human=$(token)
bob_agent=$(token)
ah=$(digest "$alice_human")
aa=$(digest "$alice_agent")
bh=$(digest "$bob_human")
ba=$(digest "$bob_agent")
accounts "$alice_human" "$alice_agent" "$bob_human" "$bob_agent" > accounts.json
accounts "$ah" "$aa" "$bh" "$ba" > accounts.sha256
chmod 644 accounts.sha256
echo "Keep accounts.json private. Distribute each credential separately."
