#!/bin/bash
# Limits what the Bootstrap worker account can reach over the network.
# Run from your own account, as an administrator:
#
#   sudo bash worker-net.sh install   apply now, and again at every start and every minute
#   sudo bash worker-net.sh status    show what is in force
#   sudo bash worker-net.sh remove    undo everything this script did
#
# The worker may open TCP connections on this Mac only: to model_door.py (11500
# and 11501), which passes on chat with the pinned models and nothing else, and
# to high ports, where tests start their own small servers. High ports that another account is listening on are closed too. It
# can't use the internet, the local network, or this Mac's name lookups. Other
# accounts aren't affected. It changes no system file: only its own firewall
# rules, one access rule on the lookup socket, and the two files named below.
set -u
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
who=outreinworker
models="11500, 11501"
anchor=com.apple/outrein-worker
sock=/var/run/mDNSResponder
label=com.outrein.bootstrap-net
dir="/Library/Application Support/OutreinBootstrap"
plist=/Library/LaunchDaemons/$label.plist
acl="user:$who deny read,write,append"

[ "$(id -u)" = 0 ] || { echo "Run it with sudo"; exit 1; }
uid=$(id -u "$who" 2>/dev/null) || { echo "There is no account $who"; exit 1; }

# High ports on which an account other than the worker is listening.
taken() {
  lsof -nP -iTCP -sTCP:LISTEN -Fun 2>/dev/null | awk -v me="$uid" '
    /^u/ { owner = substr($0, 2) }
    /^n/ { n = split($0, part, ":"); port = part[n] + 0; if (owner != me && port >= 49152) print port }' | sort -un | paste -sd, -
}

# "no state": a test server's answers leave on this account's behalf as well, and
# a rule that keeps state lets only the opening packet through.
rules() {
  others=$(taken)
  if [ -n "$others" ]; then
    echo "block return out quick inet proto tcp from any to 127.0.0.0/8 port { $others } user $who"
    echo "block return out quick inet6 proto tcp from any to ::1 port { $others } user $who"
  fi
  echo "pass out quick inet proto tcp from any to 127.0.0.1 port { $models, 49152:65535 } user $who flags any no state"
  echo "pass out quick inet6 proto tcp from any to ::1 port { $models, 49152:65535 } user $who flags any no state"
  echo "block return out quick inet proto { tcp udp } from any to any user $who"
  echo "block return out quick inet6 proto { tcp udp } from any to any user $who"
}

apply() {
  new=$(rules)
  echo "$new" | pfctl -q -n -f - 2>/dev/null || { echo "The firewall refused the rules"; return 1; }
  echo "$new" | pfctl -q -a "$anchor" -f - 2>/dev/null || { echo "Could not load the rules"; return 1; }
  pfctl -s rules 2>/dev/null | grep -q 'anchor "com.apple/\*"' || { echo "The main rules don't use com.apple anchors, so nothing is in force"; return 1; }
  pfctl -s info 2>/dev/null | grep -q 'Status: Enabled' || pfctl -q -E 2>/dev/null
  ls -le "$sock" | grep -q "user:$who deny" || chmod +a "$acl" "$sock" || { echo "Could not close name lookups"; return 1; }
}

status() {
  echo "started   $(sysctl -n kern.boottime | sed 's/.*} //')"
  echo "firewall  $(pfctl -s info 2>/dev/null | sed -n 's/^Status: \([A-Za-z]*\).*/\1/p')"
  pfctl -a "$anchor" -s rules 2>/dev/null | sed 's/^/rule      /'
  ls -le "$sock" | sed -n 's/^ *[0-9]*: /lookups   /p'
  launchctl print "system/$label" >/dev/null 2>&1 && echo "again     at every start and every minute" || echo "again     NO, it is lost at the next start"
}

case "${1:-}" in
  install)
    mkdir -p "$dir" && cp "$0" "$dir/worker-net.sh" || exit 1
    chown -R root:wheel "$dir" && chmod 755 "$dir" "$dir/worker-net.sh"
    cat > "$plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>$label</string>
  <key>ProgramArguments</key><array><string>/bin/bash</string><string>$dir/worker-net.sh</string><string>apply</string></array>
  <key>RunAtLoad</key><true/>
  <key>StartInterval</key><integer>60</integer>
</dict></plist>
PLIST
    chown root:wheel "$plist"; chmod 644 "$plist"
    launchctl bootout "system/$label" 2>/dev/null
    apply || exit 1
    launchctl bootstrap system "$plist" || { echo "Could not set it to run at every start"; exit 1; }
    sleep 1; status ;;
  apply) apply ;;
  status) status ;;
  remove)
    launchctl bootout "system/$label" 2>/dev/null
    pfctl -q -a "$anchor" -F all 2>/dev/null
    while ls -le "$sock" | grep -q "user:$who deny"; do chmod -a "$acl" "$sock" || break; done
    rm -f "$plist" "$dir/worker-net.sh"; rmdir "$dir" 2>/dev/null
    echo "Removed. The worker's network is open again." ;;
  *) sed -n '2,8p' "$0" ;;
esac
