<?php
if (!defined('_PS_VERSION_')) {
    exit;
}

class EpiccmsCatalogModuleFrontController extends ModuleFrontController
{
    public function postProcess()
    {
        header('Content-Type: application/json');
        header('Cache-Control: no-store');
        $key = (string) Configuration::get('EPICCMS_KEY');
        if ($_SERVER['REQUEST_METHOD'] !== 'POST' || !$key || !hash_equals($key, $_SERVER['HTTP_X_EPIC_CATALOG_KEY'] ?? '')) {
            http_response_code(403);
            exit('[]');
        }
        $body = json_decode(file_get_contents('php://input', false, null, 0, 2048), true);
        $q = trim((string) ($body['query'] ?? ''));
        $limit = max(1, min(25, (int) ($body['limit'] ?? 12)));
        $lang = (int) $this->context->language->id;
        $provider = 'prestashop';
        $out = [];
        if (($body['kind'] ?? '') === 'categories') {
            foreach (Category::getSimpleCategories($lang) as $row) {
                if ($q !== '' && mb_stripos($row['name'], $q) === false) {
                    continue;
                }
                $category = new Category((int) $row['id_category'], $lang);
                if (!$category->active || !$category->checkAccess((int) $this->context->customer->id)) {
                    continue;
                }
                $path = implode(' › ', array_reverse(array_column($category->getParentsCategories($lang), 'name')));
                $out[] = ['provider' => $provider, 'id' => (string) $category->id, 'name' => $category->name, 'path' => $path];
                if (count($out) >= $limit) {
                    break;
                }
            }
        } elseif (($body['kind'] ?? '') === 'products') {
            foreach (Product::searchByName($lang, $q, null, $limit * 3) ?: [] as $row) {
                $p = $this->module->visibleProduct((int) $row['id_product']);
                if (!$p) {
                    continue;
                }
                $cover = Product::getCover($p->id);
                $image = $cover ? $this->context->link->getImageLink($p->link_rewrite, $cover['id_image'], 'home_default') : null;
                $out[] = ['provider' => $provider, 'id' => (string) $p->id, 'name' => $p->name, 'productNumber' => $p->reference,
                    'price' => $p->show_price ? $p->getPrice() : null, 'stock' => (int) $row['quantity'], 'available' => (bool) $p->available_for_order,
                    'imageUrl' => $image, 'variants' => count(array_unique(array_column($p->getAttributeCombinations($lang), 'id_product_attribute')))];
                if (count($out) >= $limit) {
                    break;
                }
            }
        }
        exit(json_encode($out, JSON_THROW_ON_ERROR));
    }
}
