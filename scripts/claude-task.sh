#!/usr/bin/env bash
set -euo pipefail

project=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
cd -- "$project"
resume=()
mode=()
while (( $# )); do
    case "$1" in
        --resume)
            [[ $# -ge 2 ]] || { printf '%s\n' 'Expected a Claude session ID after --resume' >&2; exit 2; }
            resume=(--resume "$2")
            shift 2
            ;;
        --print)
            mode=(--print --output-format json)
            shift
            ;;
        *) break ;;
    esac
done
if [[ $# != 2 || ! $1 =~ ^E[0-9]+\.TS[0-9]+\.T[0-9]+$ || -z $2 ]]; then
    printf '%s\n' 'Usage: scripts/claude-task.sh [--resume SESSION_ID] [--print] E2.TS1.T1 "Task instructions"' >&2
    exit 2
fi
mcp=$(python3 -c 'import json,sys; print(json.dumps({"mcpServers":{"monst":{"type":"stdio","command":sys.argv[1],"args":["mcp"]}}}))' "$project/scripts/monstd-local.sh")
prompt=$(printf 'Monst task %s\n\nCall the Monst MCP tool spec.context with identity %s as the first repository action. If Monst context fails, report the error and stop. Proceed only with a successful response.\n\n%s' "$1" "$1" "$2")
export ENABLE_TOOL_SEARCH=false
exec claude "${resume[@]}" "${mode[@]}" --strict-mcp-config --mcp-config "$mcp" \
    --allowedTools mcp__monst__spec_context,mcp__monst__spec.context -- "$prompt"
