# Déploiement self-hosted (Docker Compose)

```bash
cp infra/.env.example infra/.env      # domaine, secrets distincts (openssl rand -hex 32)
docker compose -f infra/compose.yaml --env-file infra/.env build migrate
docker compose -f infra/compose.yaml --env-file infra/.env up -d --no-build
read -rs -p 'Mot de passe administrateur : ' password
printf '%s' "$password" | docker compose -f infra/compose.yaml --env-file infra/.env exec -T cms-api epiccms create-admin --email admin@exemple.com
unset password
```

Services : `caddy` (TLS automatique, seul service exposé), `cms-api` (HTTP, admin, MCP), `cms-worker`
(outbox, webhooks), `migrate` (exécuté avant bascule), `postgres`, `s3` (RustFS ; tout stockage S3
compatible convient), `redis` (optionnel). Images non-root, secrets injectés à l'exécution.

`migrate` construit l’image commune `epiccms:local`. Le mot de passe PostgreSQL doit être
compatible avec une URL (utiliser de l’hexadécimal). L’initialisation S3 vérifie le bucket
existant ou le crée ; après 30 échecs elle bloque le démarrage de l’API et du worker.

### Essai sur poste local

Avec Compose ≥ 2.24.4, créer `var/smoke.env` sur le modèle de `infra/.env.example`,
avec `EPICCMS_DOMAIN=localhost` et des secrets de test distincts. Après construction
de l’image, lancer ce projet isolé. Seul le port local 18443 est publié.

```bash
smoke() {
  docker compose -p epiccms-smoke --env-file var/smoke.env \
    -f infra/compose.yaml -f infra/compose.smoke.yaml "$@"
}
smoke up -d --no-build
smoke ps -a
curl -kfsS https://localhost:18443/health/ready  # certificat local de Caddy
smoke down -v  # supprime uniquement les volumes jetables de ce projet
```

## Variables principales

| Variable | Rôle |
|---|---|
| `DATABASE_URL` | PostgreSQL (source de vérité) |
| `EPICCMS_SECRET_KEY` | ≥ 32 caractères ; dérive les secrets de webhooks et signe les URL de médias. Le changer invalide les secrets webhooks (rotation nécessaire). |
| `EPICCMS_PUBLIC_URL` | URL publique (cookies `Secure` et webhooks HTTPS obligatoires si `https://`) |
| `EPICCMS_STORAGE` / `EPICCMS_S3_*` | Stockage objet |
| `EPICCMS_REDIS_URL` | Cache Delivery optionnel (repli base si indisponible) |
| `EPICCMS_EMBEDDED_WORKER` | Worker dans le processus HTTP (désactiver si `cms-worker` tourne) |
| `EPICCMS_MCP_ALLOWED_HOSTS` | En-têtes Host acceptés par `/mcp` (défaut : localhost + hôte public, `*` = désactivé) |
| `EPICCMS_METRICS_TOKEN` | Protège `/metrics` (Prometheus) |
| `EPICCMS_RATE_DELIVERY`, `_MANAGEMENT`, `_MCP` (req/s), `_LOGIN` (req/min) | Limites de débit par jeton/IP |
| `EPICCMS_MAX_UPLOAD_BYTES` | Taille maximale d'un média (défaut 20 Mo) |
| `EPICCMS_IMAGE_MAX_SIDE` | Grand côté des [variantes d’image](../api/images.md) générées par le worker (1 à 2 048 px, défaut 1 600) |
| `EPICCMS_FORM_RETENTION_DAYS` | Effacement des réponses aux [formulaires](../api/forms.md), en jours (365) |
| `EPICCMS_SESSION_TTL_HOURS`, `EPICCMS_PREVIEW_TTL_MINUTES`, `EPICCMS_APPROVAL_TTL_HOURS` | Durées de vie |
| `EPICCMS_ASSISTANT`, `EPICCMS_ASSISTANT_COMMAND` | Assistant (Epic, réécriture, SEO, traduction), désactivé par défaut ; voir [assistant](../api/assistant.md). Chaque espace doit en plus **donner son accord** avant que son contenu soit envoyé au modèle. |
| `EPICCMS_ASSISTANT_DAILY_LIMIT` | Demandes d’assistant par personne sur 24 h (défaut 200, 0 = illimité ; au-delà : HTTP 429) |
| `EPICCMS_REVIEW_BROWSER` | Navigateur Chromium pour la [relecture visuelle](../api/assistant.md#epic-regarde-ce-quil-fait) (`/usr/bin/chromium` dans l’image construite avec `--build-arg REVIEW_BROWSER=true`) |
| `EPICCMS_REVIEW_NO_SANDBOX` | Lance ce navigateur sans son bac à sable, si le conteneur n’autorise pas les espaces de noms utilisateur. À éviter : préférer un profil seccomp qui les autorise, car le navigateur affiche aussi les sites branchés aux espaces. |

## Santé et observabilité

- `/health/live` (processus), `/health/ready` (sondes en parallèle, délai de 2 s chacune).
  Base ou stockage indisponible : HTTP 503. Le cache reste facultatif.
- `/metrics` : `epiccms_http_requests_total`, `epiccms_http_request_duration_seconds`,
  `epiccms_delivery_cache_total{result}`, `epiccms_mcp_tool_calls_total`, `epiccms_outbox_pending`,
  `epiccms_webhook_deliveries_{pending,dead}`, `epiccms_mutations_total{action,actor}`.
- Logs JSON (`EPICCMS_LOG_FORMAT=json`) avec `x-request-id` propagé.

## Mise à jour et rollback

Les migrations SQL sont additives (jamais destructrices par défaut). Procédure : sauvegarde →
`migrate` → bascule `cms-api`/`cms-worker`. Rollback applicatif : redéployer l'image précédente
(compatible avec un schéma plus récent tant que les migrations restent additives).
