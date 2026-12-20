<?php

use PrestaShop\PrestaShop\Adapter\Image\ImageRetriever;
use PrestaShop\PrestaShop\Adapter\Presenter\Product\ProductListingPresenter;
use PrestaShop\PrestaShop\Adapter\Product\PriceFormatter;
use PrestaShop\PrestaShop\Adapter\Product\ProductColorsRetriever;

if (!defined('_PS_VERSION_')) {
    exit;
}

require_once __DIR__ . '/src/Delivery.php';

use EpicPick\Presta\Delivery;

class Epiccms extends Module
{
    private const SETTINGS = [
        'URL' => 'URL du serveur EpicCMS',
        'PUBLIC' => 'URL publique d’EpicCMS',
        'SPACE' => 'Espace',
        'PATH' => 'Chemin de la région d’accueil',
        'TOKEN' => 'Jeton de distribution',
        'KEY' => 'Clé catalogue (32 à 128 lettres et chiffres)',
        'SECRET' => 'Secret du webhook EpicCMS (facultatif)',
    ];

    private const SECRETS = ['TOKEN', 'KEY', 'SECRET'];
    private const HOOKS = ['displayHome', 'displayFooterProduct', 'displayFooterCategory', 'moduleRoutes'];
    /** Seconds before a published fragment is fetched again without a webhook. */
    private const TTL = 300;

    private ?Delivery $delivery = null;

    public function __construct()
    {
        $this->name = 'epiccms';
        $this->tab = 'front_office_features';
        $this->version = '0.2.0';
        $this->author = 'EpicPick';
        $this->bootstrap = true;
        $this->ps_versions_compliancy = ['min' => '9.0.0', 'max' => '9.99.99'];
        parent::__construct();
        $this->displayName = 'EpicCMS';
        $this->description = 'Contenus EpicCMS et cartes du catalogue PrestaShop.';
    }

    public function install()
    {
        return parent::install() && $this->registerHook(self::HOOKS);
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
                if ($value === '' && in_array($key, self::SECRETS, true)) {
                    $value = (string) Configuration::get('EPICCMS_' . $key);
                }
                $values[$key] = $value;
            }
            if (!preg_match('~^https?://[a-zA-Z0-9.-]+(:[0-9]+)?$~D', $values['URL'])
                || !preg_match('~^https?://[a-zA-Z0-9.-]+(:[0-9]+)?$~D', $values['PUBLIC'])
                || !preg_match('/^[a-z0-9_-]+$/D', $values['SPACE'])
                || !preg_match('/^[a-zA-Z0-9]{32,128}$/D', $values['KEY'])
                || !preg_match('/^[!-~]+$/D', $values['TOKEN'])
                || ($values['SECRET'] !== '' && !preg_match('/^[!-~]{16,256}$/D', $values['SECRET']))
                || !str_starts_with($values['PATH'], '/')
                || ($values['URL'] !== Configuration::get('EPICCMS_URL') && !Tools::getValue('epic_TOKEN'))) {
                $notice = $this->displayError('Vérifiez les deux origines sans barre finale, le chemin, l’espace et les clés. Un changement de serveur exige un nouveau jeton.');
            } else {
                foreach ($values as $key => $value) {
                    Configuration::updateValue('EPICCMS_' . $key, $value);
                }
                $this->delivery()?->invalidate();
                $notice = $this->displayConfirmation('Réglages enregistrés.');
            }
        }
        $form = '<form method="post" class="panel"><h3>EpicCMS</h3>';
        foreach (self::SETTINGS as $key => $label) {
            $secret = in_array($key, self::SECRETS, true);
            $value = $secret ? '' : htmlspecialchars((string) Configuration::get('EPICCMS_' . $key), ENT_QUOTES, 'UTF-8');
            $form .= '<div class="form-group"><label for="epic_' . $key . '">' . $label . '</label><input id="epic_' . $key
                . '" name="epic_' . $key . '" type="' . ($secret ? 'password' : 'text') . '" autocomplete="off" value="' . $value . '"></div>';
        }
        $webhook = htmlspecialchars($this->context->link->getModuleLink('epiccms', 'webhook'), ENT_QUOTES, 'UTF-8');
        return $notice . $form . '<p>Laissez les clés vides pour les conserver. Webhook à déclarer dans EpicCMS : <code>'
            . $webhook . '</code> (événements <code>content.published</code>, <code>content.unpublished</code>, <code>content.archived</code>).</p><button class="btn btn-primary" name="saveEpiccms" type="submit">Enregistrer</button></form>';
    }

    /** Published content client of the current shop, or null while the module is not configured. */
    public function delivery(): ?Delivery
    {
        $base = (string) Configuration::get('EPICCMS_URL');
        $space = (string) Configuration::get('EPICCMS_SPACE');
        $token = (string) Configuration::get('EPICCMS_TOKEN');
        if ($base === '' || $space === '' || $token === '') {
            return null;
        }
        return $this->delivery ??= new Delivery((int) $this->context->shop->id, $base, $space, $token, self::TTL);
    }

    public function locale(): string
    {
        return (string) $this->context->language->locale;
    }

    /** Campaign or region page published in EpicCMS for this language, with its SEO metadata. */
    public function page(string $path): ?array
    {
        try {
            return $this->delivery()?->pages($this->locale())[$path] ?? null;
        } catch (\RuntimeException) {
            return null;
        }
    }

    public function hookModuleRoutes()
    {
        return ['module-epiccms-page' => [
            'controller' => 'page',
            'rule' => 'campagnes/{slug}',
            'keywords' => ['slug' => ['regexp' => '[a-z0-9_-]+(?:/[a-z0-9_-]+)*', 'param' => 'slug']],
            'params' => ['fc' => 'module', 'module' => 'epiccms'],
        ]];
    }

    public function hookDisplayHome()
    {
        return $this->region((string) Configuration::get('EPICCMS_PATH'), false);
    }

    public function hookDisplayFooterProduct($params)
    {
        $id = (int) ($params['product']['id_product'] ?? $params['product']['id'] ?? Tools::getValue('id_product'));
        return $id > 0 ? $this->indexedRegion('/prestashop/products/' . $id) : '';
    }

    public function hookDisplayFooterCategory()
    {
        $controller = $this->context->controller;
        $category = $controller instanceof CategoryController ? $controller->getCategory() : null;
        return $category ? $this->indexedRegion('/prestashop/categories/' . (int) $category->id) : '';
    }

    /** Region of a product or category page, fetched only when the page index lists it. */
    private function indexedRegion(string $path): string
    {
        return $this->page($path) ? '<section class="epiccms-region">' . $this->region($path, false) . '</section>' : '';
    }

    public function region(string $path, bool $preview, string $locale = ''): string
    {
        $public = Configuration::get('EPICCMS_PUBLIC');
        $space = (string) Configuration::get('EPICCMS_SPACE');
        $delivery = $this->delivery();
        if (!$delivery || !$public || !str_starts_with($path, '/') || strlen($path) > 512) {
            return '';
        }
        try {
            $html = $delivery->fragment($path, $locale ?: $this->locale(), $preview);
        } catch (\RuntimeException) {
            $html = '';
        }
        if ($html === '') {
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
