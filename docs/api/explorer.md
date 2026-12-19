# Explorateur d’API

**API** dans le menu de l’administration (`/s/{espace}/api`) liste toutes les opérations
du contrat OpenAPI servi (`/api/v1/openapi.yaml`) : Management, Delivery, Preview et MCP.

- **Recherche** par chemin ou résumé, filtre par API.
- **Paramètres** : chemin (l’espace courant est prérempli) et requête ; les valeurs sont
  encodées dans le gabarit documenté, l’explorateur n’appelle que des chemins relatifs
  `/api/v1/…` et `/delivery/v1/…` du CMS.
- **Droits** : les requêtes partent avec la session et les droits de la personne connectée.
  Le droit requis est affiché, avec un avertissement si son rôle ne l’a pas.
- **Écritures** : `POST`, `PATCH`, `PUT` et `DELETE` restent désactivés tant que la case de
  confirmation n’est pas cochée ; elle se décoche après chaque envoi. Le corps JSON est
  prérempli depuis le schéma et vérifié avant l’envoi ; `If-Match` est disponible.
- **Delivery API** : le jeton de distribution saisi sert à cette requête uniquement et
  n’est jamais enregistré.
- **Preview et MCP** sont documentés mais non appelés (jeton d’aperçu ou client MCP requis).
- **Réponse** : statut, durée, en-têtes utiles (`content-type`, `etag`, `location`,
  `x-request-id`) et corps formaté, tronqué au-delà de 200 Ko.
- **curl** : commande équivalente avec `$EPICCMS_TOKEN` ou `$EPICCMS_DELIVERY_TOKEN` à la
  place des secrets.

Le contrat YAML est lu dans le navigateur par le paquet `yaml`, assemblé avec
l’administration (`crates/admin/api-explorer.js`) ; le modèle (opérations, URL, corps,
curl) est dans `crates/shared-contracts/src/explorer.rs`.
