#!/bin/sh
set -e
node --test "$(dirname "$0")/hidden.test.js"
node --test
