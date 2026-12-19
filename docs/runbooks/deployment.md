# Déploiement self-hosted (Docker Compose)

```bash
cp infra/.env.example infra/.env      # domaine, secrets forts (openssl rand -base64 48)
docker compose -f infra/compose.yaml --env-file infra/.env up -d --build
docker compose -f infra/compose.yaml exec -e EPICCMS_ADMIN_PASSWORD='…' cms-api epiccms create-admin --email admin@exemple.com
```

Services : `caddy` (TLS automatique, seul service exposé), `cms-api` (HTTP, admin, MCP), `cms-worker`
(outbox, webhooks), `migrate` (exécuté avant bascule), `postgres`, `s3` (RustFS ; tout stockage S3
compatible convient), `redis` (optionnel). Images non-root, secrets injectés à l'exécution.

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
| `EPICCMS_SESSION_TTL_HOURS`, `EPICCMS_PREVIEW_TTL_MINUTES`, `EPICCMS_APPROVAL_TTL_HOURS` | Durées de vie |

## Santé et observabilité

- `/health/live` (processus), `/health/ready` (base, stockage, cache) — sans secret.
- `/metrics` : `epiccms_http_requests_total`, `epiccms_http_request_duration_seconds`,
  `epiccms_delivery_cache_total{result}`, `epiccms_mcp_tool_calls_total`, `epiccms_outbox_pending`,
  `epiccms_webhook_deliveries_{pending,dead}`, `epiccms_mutations_total{action,actor}`.
- Logs JSON (`EPICCMS_LOG_FORMAT=json`) avec `x-request-id` propagé.

## Mise à jour et rollback

Les migrations SQL sont additives (jamais destructrices par défaut). Procédure : sauvegarde →
`migrate` → bascule `cms-api`/`cms-worker`. Rollback applicatif : redéployer l'image précédente
(compatible avec un schéma plus récent tant que les migrations restent additives).
