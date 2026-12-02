#!/bin/sh
set -eu

current=$1
staging=$2
pid=$3
replacement="$staging/release/Sect Forge.app"
backup="$staging/previous.app"

while [ "$pid" -gt 0 ] && kill -0 "$pid" 2>/dev/null; do
    /bin/sleep 0.2
done

# Both bundles sit on the same volume. Roll back if the new bundle cannot be moved.
if [ ! -d "$replacement" ] || [ ! -d "$current" ]; then
    echo "Sect Forge update: unable to locate the installed or staged application." >&2
    exit 1
fi
/bin/mv "$current" "$backup"
if ! /bin/mv "$replacement" "$current"; then
    /bin/mv "$backup" "$current"
    exit 1
fi
/bin/rm -rf "$staging"
