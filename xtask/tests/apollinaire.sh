#!/bin/sh
# Stands in for apollinaire in the corpus tests: draws a diagram unless it says to hang or fail.
# Checked in, because a test that writes a script and runs it at once can find it still open.
read -r first
[ "$first" = hang ] && exec sleep 60
cat > /dev/null
[ "$first" = "pie fail" ] && exit 2
echo drawn
