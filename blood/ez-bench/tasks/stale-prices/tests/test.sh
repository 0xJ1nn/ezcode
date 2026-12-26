#!/bin/sh
set -e
PYTHONPATH=. python3 "$(dirname "$0")/hidden.py"
python3 -m unittest discover -s tests -t .
