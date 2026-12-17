#!/bin/bash
# Prints which commands Debian's archive provides for an image's own apt sources
# (ADR 0030), sorted `<command>\t<package>` lines: one per package that has a
# program by that name directly in usr/bin, usr/sbin, bin, sbin or usr/games, and
# `<command>\t` (no package) for a name Debian has only in another bin folder,
# where an alternative links it from (cc, c++, java: /usr/bin/cc is made by
# update-alternatives, so no package lists it). The guest agent reads it from the
# system layer: a missing command Debian has is the machine's to install, never
# asked of the computer.
#
# Debian ships no command-not-found index of its own; its Contents files list
# every package's files. apt fetches them like any index, checked against the
# archive's signed Release files with the image's own keys, with lists of its own
# (the image is not touched).
# Usage: linux-commands.sh <mounted root> <architecture> [proxy-url] > linux-commands
set -euo pipefail
ROOT=$1 ARCH=$2 PROXY=${3:-}
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/lists/partial" "$WORK/cache/archives/partial" "$WORK/parts" "$WORK/sources"
# The image's sources, checked with the image's own keys (not the builder's).
for SOURCES in "$ROOT"/etc/apt/sources.list.d/*.sources; do
  sed "s|^Signed-By: /|Signed-By: $ROOT/|" "$SOURCES" > "$WORK/sources/$(basename "$SOURCES")"
done

# apt's whole configuration for this: read first (APT_CONFIG), so nothing of the
# builder's own apt setup comes in. apt-file's index target: Contents-<architecture>
# of each source, and Contents-all (architecture-independent packages: python3-pip,
# npm…); no other index is fetched.
cat > "$WORK/apt.conf" <<CONF
Dir::Etc::Main "/dev/null";
Dir::Etc::Parts "$WORK/parts";
Dir::Etc::SourceList "/dev/null";
Dir::Etc::SourceParts "$WORK/sources";
Dir::State::Lists "$WORK/lists";
Dir::Cache "$WORK/cache";
APT::Architecture "$ARCH";
APT::Architectures { "$ARCH"; "all"; };
Acquire::Languages "none";
Acquire::IndexTargets::deb::Packages::DefaultEnabled "false";
Acquire::IndexTargets::deb::Translations::DefaultEnabled "false";
Acquire::IndexTargets::deb::Contents-deb {
  MetaKey "\$(COMPONENT)/Contents-\$(ARCHITECTURE)";
  ShortDescription "Contents-\$(ARCHITECTURE)";
  Description "\$(RELEASE)/\$(COMPONENT) \$(ARCHITECTURE) Contents (deb)";
  flatMetaKeyFormat "Contents-\$(ARCHITECTURE)";
  flatDescription "\$(RELEASE) Contents (deb)";
  KeepCompressed "true";
};
CONF
if [ -n "$PROXY" ]; then
  printf 'Acquire::http::Proxy "%s";\nAcquire::https::Proxy "%s";\n' "$PROXY" "$PROXY" >> "$WORK/apt.conf"
fi
export APT_CONFIG="$WORK/apt.conf"
apt-get -q update >&2

# A suite that publishes no Contents-all (the security archive) has none to read.
FILES=()
for FILE in $(apt-get indextargets --format '$(FILENAME)' 'Created-By: Contents-deb'); do
  if [ -f "$FILE" ]; then FILES+=("$FILE"); fi
done
if [ "${#FILES[@]}" -eq 0 ]; then
  echo "linux-commands.sh: apt fetched no Contents files" >&2
  exit 1
fi
for FILE in "${FILES[@]}"; do
  /usr/lib/apt/apt-helper cat-file "$FILE"
done | awk '
  # <path> <section/package>[,<section/package>...]; the path may hold spaces.
  {
    list = $NF
    path = substr($0, 1, length($0) - length(list))
    sub(/[ \t]+$/, "", path)
    n = split(path, parts, "/")
    name = parts[n]
    dir = substr(path, 1, length(path) - length(name) - 1)
    if (name !~ /^[A-Za-z0-9_][A-Za-z0-9._+-]*$/ || length(name) > 64) next
    if (dir != "usr/bin" && dir != "usr/sbin" && dir != "bin" && dir != "sbin" && dir != "usr/games") {
      if (dir ~ /(^|\/)s?bin$/) print name "\t"
      next
    }
    m = split(list, packages, ",")
    for (i = 1; i <= m; i++) {
      package = packages[i]
      sub(/.*\//, "", package)
      if (package ~ /^[a-z0-9][a-z0-9.+-]*$/) print name "\t" package
    }
  }' | LC_ALL=C sort -u | awk -F'\t' '
  # A name some package has on PATH needs no line saying Debian has it elsewhere.
  held != "" && $1 != held { print held "\t" }
  { held = "" }
  $2 == "" { held = $1; next }
  { print }
  END { if (held != "") print held "\t" }'
