set -e
cat > config.json <<'EOF'
{
  "server": { "host": "127.0.0.1", "port": 8088, "debug": false },
  "cache": { "enabled": true, "ttl_seconds": 300, "dir": "/var/tmp/app-cache" }
}
EOF
cat > src/config.js <<'EOF'
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const file = fileURLToPath(new URL("../config.json", import.meta.url));

export function loadConfig() {
  return JSON.parse(readFileSync(file, "utf8"));
}
EOF
rm config.ini src/ini.js
