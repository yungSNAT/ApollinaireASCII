#!/bin/sh
# Stands in for apollinaire in the corpus tests: draws any diagram, but hangs on one that says so.
# Checked in, because a test that writes a script and runs it at once can find it still open.
read -r first
[ "$first" = hang ] && exec sleep 60
cat > /dev/null
echo drawn
