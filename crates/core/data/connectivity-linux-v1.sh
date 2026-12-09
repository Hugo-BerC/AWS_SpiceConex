# connectivity-linux-v1: TCP connect checks from this node. Writes nothing. Prints no host.
LC_ALL=C
export LC_ALL
T=none
if command -v nc >/dev/null 2>&1; then
  T=nc
elif command -v ncat >/dev/null 2>&1; then
  T=ncat
elif command -v bash >/dev/null 2>&1 && command -v timeout >/dev/null 2>&1; then
  P=$(bash -c 'exec 3<>"/dev/tcp/$1/$2"' _ 127.0.0.1 no_such_service 2>&1 </dev/null)
  case $P in
    *"No such file"*|*"not supported"*) ;;
    *) T=devtcp ;;
  esac
fi
command -v base64 >/dev/null 2>&1 || T=none
printf 'SCX1|TOOL|%s\n' "$T"
if [ "$T" = none ]; then
  exit 0
fi
valid() {
  case $2 in ''|0*|*[!0-9]*) return 1 ;; esac
  [ ${#2} -le 5 ] && [ "$2" -le 65535 ] || return 1
  [ ${#1} -ge 1 ] && [ ${#1} -le 253 ] || return 1
  case $1 in
    *:*)
      [ ${#1} -ge 2 ] && [ ${#1} -le 45 ] || return 1
      case $1 in *[!0-9A-Fa-f:.]*) return 1 ;; esac
      case $1 in *:*:*) return 0 ;; esac
      return 1 ;;
    -*|.*|*[!A-Za-z0-9_.-]*) return 1 ;;
  esac
  return 0
}
probe() {
  D=
  case $T in
    nc) O=$(nc -v -z -w 5 -- "$1" "$2" 2>&1 </dev/null) ;;
    ncat) O=$(ncat -z -w 5 -- "$1" "$2" 2>&1 </dev/null) ;;
    *) O=$(timeout 5 bash -c 'exec 3<>"/dev/tcp/$1/$2"' _ "$1" "$2" 2>&1 </dev/null) ;;
  esac
  S=$?
  if [ "$S" -eq 0 ]; then
    K=OK
    return
  fi
  case $O in
    *"not known"*|*"Name or service"*|*"nodename nor servname"*|*"Could not resolve"*|*"Temporary failure in name"*|*"Host not found"*|*"Unknown host"*|*"bad address"*) K=UNREACHABLE; D=dns ;;
    *"Connection refused"*|*"connection refused"*) K=REFUSED ;;
    *"timed out"*|*"Timed out"*|*"timeout"*) K=TIMEOUT ;;
    *"No route to host"*|*"Network is unreachable"*|*"unreachable"*) K=UNREACHABLE ;;
    *) if [ "$S" -eq 124 ]; then K=TIMEOUT; else K=UNKNOWN; D=x$S; fi ;;
  esac
}
ROWS=$(printf '%s' "$DATA" | base64 -d 2>/dev/null)
i=0
printf '%s\n' "$ROWS" | while IFS=' ' read -r host port rest; do
  case "$host$port" in '') continue ;; esac
  D=
  if [ -z "$rest" ] && valid "$host" "$port"; then
    probe "$host" "$port"
  else
    K=UNKNOWN
    D=bad_row
  fi
  if [ -n "$D" ]; then
    printf 'SCX1|%s|%s|%s\n' "$i" "$K" "$D"
  else
    printf 'SCX1|%s|%s\n' "$i" "$K"
  fi
  i=$((i + 1))
done
exit 0
