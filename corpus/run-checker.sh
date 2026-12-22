#!/bin/sh
# Launcher only; checker logic lives in checker.py.
exec python3 "$(dirname "$0")/checker.py" "$@"
