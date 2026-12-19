# Sauvegarde et restauration

La base PostgreSQL et le stockage objet doivent être sauvegardés ensemble (les médias sont
référencés par clé `spaces/<space>/assets/<asset>`).
Suspendre les écritures et arrêter le worker pour obtenir un ensemble cohérent.
Conserver la clé applicative séparément dans un gestionnaire de secrets. Les exemples
Bash supposent que `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` et `AWS_DEFAULT_REGION`
sont exportés pour le stockage cible. Utiliser un répertoire neuf et privé par sauvegarde.

```bash
# sauvegarde (depuis la racine)
umask 077
mkdir -p backup/s3
s3() {
  docker run --rm --network epiccms_default -v "$PWD/backup:/b" \
    -e AWS_ACCESS_KEY_ID -e AWS_SECRET_ACCESS_KEY -e AWS_DEFAULT_REGION \
    amazon/aws-cli --endpoint-url http://s3:9000 s3 "$@"
}
docker compose -f infra/compose.yaml exec -T postgres pg_dump -U epiccms -Fc epiccms > backup/epiccms.dump
s3 sync s3://epiccms /b/s3
```

Sur une instance isolée avec une base neuve **avant migration**, un bucket vide et
les identifiants de destination, reprendre la fonction `s3` ci-dessus et exécuter :

```bash
docker compose -f infra/compose.yaml exec -T postgres pg_restore -U epiccms -d epiccms --exit-on-error < backup/epiccms.dump
s3 sync /b/s3 s3://epiccms
```

Vérifier le code de sortie de chaque étape. Comparer les SHA-256 des objets relus aux
empreintes des médias prêts. Avec un cache vide, vérifier `/health/ready`, puis la
révision d’une page connue via Delivery et le téléchargement d’un média. En exercice,
garder le worker arrêté ou isoler les webhooks des destinations de production.

Export applicatif portable (indépendant d'EpicCMS, sans secrets) :
`GET /api/v1/spaces/{space}/export?assets=true` (ZIP : manifest, schémas, dossiers, contenus,
redirections, médias, checksums) ; réimport idempotent par `POST /api/v1/spaces/{space}/import?dryRun=true`.

Exercice réalisé lors de la recette : voir [RAPPORT.md](../recette/RAPPORT.md) (dump → base neuve → restauration → contrôle Delivery).
Restreindre l'accès aux sauvegardes : elles contiennent des données personnelles (e-mails) et des hashes de jetons.
