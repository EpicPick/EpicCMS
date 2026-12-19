// Reads the served OpenAPI contract (YAML) for the API explorer of the admin.
import { parse } from 'yaml';

window.epicOpenApiJson = (text) => JSON.stringify(parse(text, { maxAliasCount: 100 }));
