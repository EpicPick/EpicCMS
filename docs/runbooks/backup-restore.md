# Sauvegarde et restauration

La base PostgreSQL et le stockage objet doivent être sauvegardés ensemble (les médias sont
référencés par clé `spaces/<space>/assets/<asset>`).

```bash
# sauvegarde
docker compose -f infra/compose.yaml exec -T postgres pg_dump -U epiccms -Fc epiccms > backup/epiccms.dump
docker run --rm --network epiccms_default -v "$PWD/backup:/b" amazon/aws-cli --endpoint-url http://s3:9000 s3 sync s3://epiccms /b/s3
# restauration (base vide)
docker compose -f infra/compose.yaml exec -T postgres pg_restore -U epiccms -d epiccms --clean --if-exists < backup/epiccms.dump
docker run --rm --network epiccms_default -v "$PWD/backup:/b" amazon/aws-cli --endpoint-url http://s3:9000 s3 sync /b/s3 s3://epiccms
```

Export applicatif portable (indépendant d'EpicCMS, sans secrets) :
`GET /api/v1/spaces/{space}/export?assets=true` (ZIP : manifest, schémas, dossiers, contenus,
redirections, médias, checksums) ; réimport idempotent par `POST /api/v1/spaces/{space}/import?dryRun=true`.

Exercice réalisé lors de la recette : voir [RAPPORT.md](../recette/RAPPORT.md) (dump → base neuve → restauration → contrôle Delivery).
Restreindre l'accès aux sauvegardes : elles contiennent des données personnelles (e-mails) et des hashes de jetons.
