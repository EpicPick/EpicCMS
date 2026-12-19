#!/usr/bin/env sh
# Independent HTTP client example (no SDK): read a published page and its sitemap.
# Usage: EPICCMS=http://localhost:8080 TOKEN=ecms_dlv_... SPACE=atelier ./fetch-content.sh /services fr-FR
set -eu
CMS="${EPICCMS:-http://localhost:8080}"
PATH_ARG="${1:-/}"
LOCALE="${2:-fr-FR}"
curl -fsS -H "Authorization: Bearer $TOKEN" "$CMS/delivery/v1/$SPACE/content?slug=$PATH_ARG&locale=$LOCALE&fallback=chain&resolve=1"
echo
# Conditional request: replays the ETag and expects 304 Not Modified
ETAG=$(curl -fsSI -H "Authorization: Bearer $TOKEN" "$CMS/delivery/v1/$SPACE/content?slug=$PATH_ARG&locale=$LOCALE" | tr -d '\r' | awk -F': ' 'tolower($1)=="etag"{print $2}')
curl -s -o /dev/null -w "conditional GET: %{http_code}\n" -H "Authorization: Bearer $TOKEN" -H "If-None-Match: $ETAG" "$CMS/delivery/v1/$SPACE/content?slug=$PATH_ARG&locale=$LOCALE"
curl -fsS -H "Authorization: Bearer $TOKEN" "$CMS/delivery/v1/$SPACE/sitemap"
echo
