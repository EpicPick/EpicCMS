<?php

use PrestaShop\PrestaShop\Adapter\Image\ImageRetriever;
use PrestaShop\PrestaShop\Adapter\Presenter\Product\ProductListingPresenter;
use PrestaShop\PrestaShop\Adapter\Product\PriceFormatter;
use PrestaShop\PrestaShop\Adapter\Product\ProductColorsRetriever;

if (!defined('_PS_VERSION_')) {
    exit;
}

class Epiccms extends Module
{
    private const SETTINGS = [
        'URL' => 'URL du serveur EpicCMS',
        'PUBLIC' => 'URL publique d’EpicCMS',
        'SPACE' => 'Espace',
        'PATH' => 'Chemin de la région d’accueil',
        'TOKEN' => 'Jeton de distribution',
        'KEY' => 'Clé catalogue (32 à 128 lettres et chiffres)',
    ];

    public function __construct()
    {
        $this->name = 'epiccms';
        $this->tab = 'front_office_features';
        $this->version = '0.1.0';
        $this->author = 'EpicPick';
        $this->bootstrap = true;
        $this->ps_versions_compliancy = ['min' => '9.0.0', 'max' => '9.99.99'];
        parent::__construct();
        $this->displayName = 'EpicCMS';
        $this->description = 'Contenus EpicCMS et cartes du catalogue PrestaShop.';
    }

    public function install()
    {
        return parent::install() && $this->registerHook('displayHome');
    }

    public function uninstall()
    {
        foreach (array_keys(self::SETTINGS) as $key) {
            Configuration::deleteByName('EPICCMS_' . $key);
        }
        return parent::uninstall();
    }

    public function getContent()
    {
        $notice = '';
        if (Tools::isSubmit('saveEpiccms') && $_SERVER['REQUEST_METHOD'] === 'POST') {
            $values = [];
            foreach (self::SETTINGS as $key => $label) {
                $value = trim((string) Tools::getValue('epic_' . $key));
                if ($value === '' && in_array($key, ['TOKEN', 'KEY'], true)) {
                    $value = (string) Configuration::get('EPICCMS_' . $key);
                }
                $values[$key] = $value;
            }
            if (!preg_match('~^https?://[a-zA-Z0-9.-]+(:[0-9]+)?$~D', $values['URL'])
                || !preg_match('~^https?://[a-zA-Z0-9.-]+(:[0-9]+)?$~D', $values['PUBLIC'])
                || !preg_match('/^[a-z0-9_-]+$/D', $values['SPACE'])
                || !preg_match('/^[a-zA-Z0-9]{32,128}$/D', $values['KEY'])
                || !preg_match('/^[!-~]+$/D', $values['TOKEN'])
                || !str_starts_with($values['PATH'], '/')
                || ($values['URL'] !== Configuration::get('EPICCMS_URL') && !Tools::getValue('epic_TOKEN'))) {
                $notice = $this->displayError('Vérifiez les deux origines sans barre finale, le chemin, l’espace et les clés. Un changement de serveur exige un nouveau jeton.');
            } else {
                foreach ($values as $key => $value) {
                    Configuration::updateValue('EPICCMS_' . $key, $value);
                }
                $notice = $this->displayConfirmation('Réglages enregistrés.');
            }
        }
        $form = '<form method="post" class="panel"><h3>EpicCMS</h3>';
        foreach (self::SETTINGS as $key => $label) {
            $secret = in_array($key, ['TOKEN', 'KEY'], true);
            $value = $secret ? '' : htmlspecialchars((string) Configuration::get('EPICCMS_' . $key), ENT_QUOTES, 'UTF-8');
            $form .= '<div class="form-group"><label for="epic_' . $key . '">' . $label . '</label><input id="epic_' . $key
                . '" name="epic_' . $key . '" type="' . ($secret ? 'password' : 'text') . '" autocomplete="off" value="' . $value . '"></div>';
        }
        return $notice . $form . '<p>Laissez les clés vides pour les conserver.</p><button class="btn btn-primary" name="saveEpiccms" type="submit">Enregistrer</button></form>';
    }

    public function hookDisplayHome()
    {
        return $this->region((string) Configuration::get('EPICCMS_PATH'), false);
    }

    public function region(string $path, bool $preview, string $locale = ''): string
    {
        $base = Configuration::get('EPICCMS_URL');
        $public = Configuration::get('EPICCMS_PUBLIC');
        $space = Configuration::get('EPICCMS_SPACE');
        $token = Configuration::get('EPICCMS_TOKEN');
        if (!$base || !$public || !$space || !$token || !str_starts_with($path, '/') || strlen($path) > 512) {
            return '';
        }
        $query = http_build_query(['slug' => $path, 'locale' => $locale ?: $this->context->language->locale, 'theme' => 0]);
        $request = curl_init($base . '/delivery/v1/' . rawurlencode($space) . '/render?' . $query);
        $html = '';
        curl_setopt_array($request, [
            CURLOPT_HTTPHEADER => ['Authorization: Bearer ' . $token, 'Accept: text/html'],
            CURLOPT_FOLLOWLOCATION => false, CURLOPT_TIMEOUT => 4, CURLOPT_PROTOCOLS => CURLPROTO_HTTPS | CURLPROTO_HTTP,
            CURLOPT_WRITEFUNCTION => static function ($handle, $chunk) use (&$html) {
                if (strlen($html) + strlen($chunk) > 2000000) {
                    return 0;
                }
                $html .= $chunk;
                return strlen($chunk);
            },
        ]);
        if (!curl_exec($request) || curl_getinfo($request, CURLINFO_RESPONSE_CODE) !== 200
            || !str_starts_with($html, '<epic-region ') || !str_ends_with(rtrim($html), '</epic-region>')) {
            if (!$preview) {
                return '';
            }
            $html = '<epic-region data-epic-space="' . htmlspecialchars($space, ENT_QUOTES) . '" data-epic-field="body"></epic-region>';
        }
        $items = [];
        preg_match_all('~data-epic-product="(ps-[0-9]+)"[^>]*><slot name="(product-[a-zA-Z0-9-]+)"~', $html, $matches, PREG_SET_ORDER);
        foreach ($matches as [, $id, $slot]) {
            $items[$slot] = compact('id');
        }
        preg_match_all('~data-epic-(category|collection)="(ps-[0-9]+|sale|newest|topseller)" data-epic-limit="([0-9]+)"(?: data-epic-order="([a-z-]+)")?><slot name="(category-[a-zA-Z0-9-]+)"~', $html, $matches, PREG_SET_ORDER);
        foreach ($matches as [, $type, $id, $limit, $order, $slot]) {
            $items[$slot] = [($type === 'collection' ? 'collection' : 'id') => $id, 'limit' => $limit, 'order' => $order];
        }
        $light = '';
        foreach ($this->boxes($items) as $slot => $box) {
            $light .= '<div class="epic-product-box" slot="' . $slot . '">' . $box . '</div>';
        }
        $attrs = ' data-epic-path="' . htmlspecialchars($path, ENT_QUOTES) . '"';
        if ($preview) {
            $attrs .= ' data-epic-boxes="' . htmlspecialchars($this->context->link->getModuleLink('epiccms', 'boxes'), ENT_QUOTES) . '"';
        }
        $html = substr_replace($html, $attrs, strlen('<epic-region'), 0);
        return substr_replace($html, $light, strrpos($html, '</epic-region>'), 0)
            . '<script type="module" src="' . htmlspecialchars($public, ENT_QUOTES) . '/sdk/epic-region.js"></script>';
    }

    public function visibleProduct(int $id): ?Product
    {
        $product = new Product($id, false, (int) $this->context->language->id);
        return Validate::isLoadedObject($product) && $product->active && $product->isAssociatedToShop()
            && in_array($product->visibility, ['both', 'catalog'], true) && $product->checkAccess((int) $this->context->customer->id)
            ? $product : null;
    }

    private function listing(array $item, int $limit): array
    {
        $lang = (int) $this->context->language->id;
        if (isset($item['collection'])) {
            return match ($item['collection']) {
                'newest' => Product::getNewProducts($lang, 0, $limit) ?: [],
                'sale' => Product::getPricesDrop($lang, 1, $limit) ?: [],
                'topseller' => ProductSale::getBestSales($lang, 0, $limit) ?: [],
                default => [],
            };
        }
        if (!preg_match('/^ps-([1-9][0-9]{0,9})$/D', (string) ($item['id'] ?? ''), $m)) {
            return [];
        }
        $category = new Category((int) $m[1], $lang);
        if (!Validate::isLoadedObject($category) || !$category->active || !$category->isAssociatedToShop()
            || !$category->checkAccess((int) $this->context->customer->id)) {
            return [];
        }
        if (($item['order'] ?? '') === 'topseller') {
            $rows = ProductSale::getBestSales($lang, 1, 100) ?: [];
            $matches = array_filter($rows, static fn ($row) => Product::idIsOnCategoryId(
                $row['id_product'], [['id_category' => $category->id]]
            ));
            return array_slice($matches, 0, $limit);
        }
        [$field, $direction] = match ($item['order'] ?? '') {
            'price-asc' => ['price', 'asc'], 'price-desc' => ['price', 'desc'],
            'newest' => ['date_add', 'desc'], 'name-asc' => ['name', 'asc'],
            default => ['position', 'asc'],
        };
        return $category->getProducts($lang, 1, $limit, $field, $direction) ?: [];
    }

    public function boxes(array $items): array
    {
        $settings = (new ProductPresenterFactory($this->context))->getPresentationSettings();
        $assembler = new ProductAssembler($this->context);
        $presenter = new ProductListingPresenter(new ImageRetriever($this->context->link), $this->context->link,
            new PriceFormatter(), new ProductColorsRetriever(), $this->context->getTranslator());
        $result = [];
        foreach ($items as $slot => $item) {
            if (!is_array($item) || !is_string($item['id'] ?? '') || !is_scalar($item['limit'] ?? 8)
                || !preg_match('/^(category|product)-[a-zA-Z0-9-]{1,64}$/D', (string) $slot, $m)) {
                continue;
            }
            $grid = $m[1] === 'category';
            $rows = $grid ? $this->listing($item, max(1, min(24, (int) ($item['limit'] ?? 8)))) : [];
            if (!$grid && preg_match('/^ps-([1-9][0-9]{0,9})$/D', (string) ($item['id'] ?? ''), $id)) {
                $rows[] = ['id_product' => (int) $id[1]];
            }
            $cards = '';
            foreach ($rows as $row) {
                if (!$this->visibleProduct((int) $row['id_product'])) {
                    continue;
                }
                $product = $presenter->present($settings, $assembler->assembleProduct($row), $this->context->language);
                $template = $this->context->smarty->createTemplate('catalog/_partials/miniatures/product.tpl');
                $template->assign(['product' => $product, 'productClasses' => $grid ? 'col-12 col-sm-6 col-lg-3' : 'col-12']);
                $cards .= $template->fetch();
            }
            if ($cards !== '') {
                $result[$slot] = $grid ? '<div class="products row">' . $cards . '</div>' : $cards;
            }
        }
        return $result;
    }
}
