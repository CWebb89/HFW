#!/usr/bin/env fish
# Prepare the physical comparison locally. No uploads or printer connection.
cd (dirname (status filename))/..; or exit 1
cargo build --release -p hfw-cli; or exit 1
exec .venv/bin/python scripts/print_coupons.py
