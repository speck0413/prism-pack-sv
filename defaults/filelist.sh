#!/bin/sh
# Prints the source files of a file list ($1), one per line: comments, blank lines and option
# lines (+incdir+..., -D...) are left out. Paths are relative to the current folder.
sed -e 's://.*$::' -e 's:#.*$::' "$1" | awk 'NF && $1 !~ /^[+-]/ { print $1 }'
