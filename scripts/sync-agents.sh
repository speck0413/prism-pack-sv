#!/bin/sh
# Copies agents/*.md into each workflows/<flow>/agents/ for the files that flow's states name,
# so every workflow folder is complete on its own. A test checks the copies are identical.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
for wf in "$here"/workflows/*/; do
  rm -rf "$wf/agents"
  names=$(grep -o 'agent_spec = ".prism/agents/[^"]*"' "$wf/workflow.toml" | sed 's:.*/::; s:"$::' | sort -u)
  [ -z "$names" ] && continue
  mkdir -p "$wf/agents"
  for n in $names; do cp "$here/agents/$n" "$wf/agents/$n"; done
done
echo "workflow agents synced"
