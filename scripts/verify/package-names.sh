#!/bin/bash
# Asks a Linux distribution's own package manager about the packages the
# Command helper names (LINUX in src-tauri/src/tools/command_helper.rs). Run it
# inside that distribution, as root:
#
#   docker run --rm -v "$PWD:/aru" archlinux bash /aru/scripts/verify/package-names.sh
#
# Fails for a package that isn't there. .github/workflows/package-names.yml
# runs it on each one.
table=$(dirname "$0")/../../src-tauri/src/tools/command_helper.rs
for m in apt-get dnf pacman zypper xbps-install apk; do command -v $m >/dev/null && break; done
case $m in
  apt-get) id=apt; apt-get update -qq; there() { apt-cache show "$1" 2>/dev/null | grep -q ^Package; } ;;
  dnf) id=dnf; dnf -q makecache; there() { [ -n "$(dnf -q repoquery --whatprovides "$1" 2>/dev/null)" ]; } ;;
  pacman) id=pacman; pacman -Sy >/dev/null; there() { pacman -Si "$1" >/dev/null 2>&1; } ;;
  zypper) id=zypper; zypper -q ref; there() { zypper -q search -x "$1" >/dev/null 2>&1; } ;;
  xbps-install) id=xbps; xbps-install -S >/dev/null; there() { xbps-query -R "$1" >/dev/null 2>&1; } ;;
  apk) id=apk; apk update -q; there() { [ -n "$(apk search -x "$1")" ]; } ;;
esac
bad=0 n=0
# Each line: the command, its usual package, the distributions' other names.
while IFS=$'\t' read -r cmd usual others; do
  pkg=$usual
  for o in $others; do [ "${o%%:*}" = $id ] && pkg=${o#*:}; done
  [ "$pkg" = - ] && continue
  n=$((n + 1))
  # "a|b" is a, or b on versions without a; "a%b" is both.
  case $pkg in *'|'*)
    ok=0
    for p in ${pkg//|/ }; do there "$p" && ok=1; done
    [ $ok = 1 ] || { echo "FAIL  $cmd: $id has none of $pkg"; bad=1; }
    continue ;;
  esac
  for p in ${pkg//%/ }; do
    there "$p" || { echo "FAIL  $cmd: $id has no $p"; bad=1; }
  done
done < <(sed -n '/^pub const LINUX/,/^];/s/^ *("\([^"]*\)", "\([^"]*\)", "\([^"]*\)").*/\1\t\2\t\3/p' "$table")
[ $n -gt 50 ] || { echo "FAIL  only read $n packages from the table"; bad=1; }
[ $bad = 0 ] && echo "PASS  all $n packages are in $id"
exit $bad
