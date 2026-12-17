#!/bin/sh
set -eu
if [ "${1:-}" = serve ] && [ -n "${ACCOUNTS_SHA256:-}" ] && [ -z "${ISSUER:-}" ]; then
  umask 077
  TOKEN_FILE=$(mktemp /tmp/agent-connect.XXXXXXXX)
  export TOKEN_FILE
  printf '%s' "$ACCOUNTS_SHA256" > "$TOKEN_FILE"
  unset ACCOUNTS_SHA256
fi
exec agent-connect "$@"
