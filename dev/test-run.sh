#!/bin/sh
# Cargo runs each test binary through this script, as `runner` in .cargo/config.toml says. GLib reads the data, cache and config folders once, on first use, so they must be in the environment before the binary starts. A test binary, one under a `deps` folder or, in the build layout of newer cargo, under `build/<package>/<hash>/out`, runs with those folders in a temporary folder, removed afterwards, and its session bus pointed at a socket that doesn't exist, so it never reaches the developer's data, cache, config or session bus. Anything else, such as the app run by `cargo run`, runs unchanged.
case "$1" in
  */deps/* | */build/*/out/*) ;;
  *) exec "$@" ;;
esac

home=$(mktemp -d) || exit 1
XDG_DATA_HOME="$home/data" \
  XDG_CACHE_HOME="$home/cache" \
  XDG_CONFIG_HOME="$home/config" \
  DBUS_SESSION_BUS_ADDRESS="unix:path=$home/no-bus" \
  "$@"
status=$?
rm -rf "$home"
exit "$status"
