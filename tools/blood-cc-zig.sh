#!/bin/bash
# clang stand-in for the Blood compiler on a machine without clang (no sudo needed):
# compile with zig's bundled clang, link with the system gcc.
# zig cc refuses the bare `--` separator, LLVM-style triples and -march names, so adapt them.
# Limit: Blood packages that ship C sources (pkg/ui, for one) are refused, because zig keeps its
# builtin headers outside the directories Blood allows. Those need a real clang.
args=(); compile=0
for a in "$@"; do
  case "$a" in
    --) ;;
    -c|-E) compile=1; args+=("$a") ;;
    --target=*-unknown-linux-gnu) args+=(-target "$(echo "${a#--target=}" | sed 's/-unknown-linux-gnu/-linux-gnu/')") ;;
    *-unknown-linux-gnu) args+=("${a/-unknown-linux-gnu/-linux-gnu}") ;;
    -march=*) m="${a#-march=}"; args+=("-mcpu=${m//-/_}") ;;
    *) args+=("$a") ;;
  esac
done
if [ $compile = 1 ] || [ "${args[0]}" = "--version" ]; then
  exec $HOME/.local/share/mise/installs/zig/0.15.2/zig cc "${args[@]}"
fi
link=(); skip=0
for a in "${args[@]}"; do
  if [ $skip = 1 ]; then skip=0; continue; fi
  case "$a" in -target) skip=1 ;; -mcpu=*) ;; *) link+=("$a") ;; esac
done
exec gcc "${link[@]}"
