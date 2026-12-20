<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Region;

/**
 * Pure helpers around the <epic-region> markup produced by the EpicCMS render
 * endpoint. No Shopware dependency: covered by tests/run.php.
 */
final class Markup
{
    private const PRODUCT = '/<article class="product" data-epic-product="([0-9a-f]{32})"[^>]*><slot name="(product-[A-Za-z0-9-]{1,64})">/';

    /**
     * Product slots of a region, in document order.
     *
     * @return array<string, string> slot name => Shopware product id
     */
    public static function productSlots(string $html): array
    {
        preg_match_all(self::PRODUCT, $html, $m, PREG_SET_ORDER);
        $slots = [];
        foreach ($m as [, $id, $slot]) {
            $slots[$slot] = $id;
        }

        return $slots;
    }

    /** @return array<string,array{?string,int,string}> */
    public static function categorySlots(string $html): array
    {
        preg_match_all('/<div class="category-products" data-epic-category="([0-9a-f]{32})" data-epic-limit="([0-9]{1,2})" data-epic-order="([a-z-]+)"><slot name="(category-[A-Za-z0-9-]{1,64})">/', $html, $matches, PREG_SET_ORDER);
        $slots = [];
        foreach ($matches as [, $id, $limit, $order, $slot]) {
            $slots[$slot] = [$id, max(1, min(24, (int) $limit)), $order];
        }
        preg_match_all('/<div class="category-products" data-epic-collection="(newest|sale|topseller)" data-epic-limit="([0-9]{1,2})"><slot name="(category-[A-Za-z0-9-]{1,64})">/', $html, $matches, PREG_SET_ORDER);
        foreach ($matches as [, $collection, $limit, $slot]) {
            $slots[$slot] = [null, max(1, min(24, (int) $limit)), $collection];
        }

        return $slots;
    }

    /**
     * Appends the shop's product boxes to the region's light DOM, where the browser
     * projects each into its slot. Boxes keep the storefront's styles and scripts.
     *
     * @param array<string, string> $boxes slot name => HTML rendered by the theme
     */
    public static function withSlots(string $html, array $boxes): string
    {
        $end = strrpos($html, '</epic-region>');
        if ($end === false || $boxes === []) {
            return $html;
        }
        $light = '';
        foreach ($boxes as $slot => $box) {
            if (!preg_match('/^(product|category)-[A-Za-z0-9-]{1,64}$/D', $slot)) {
                continue;
            }
            $light .= '<div slot="' . $slot . '" class="epic-product-box">' . $box . '</div>';
        }

        return substr($html, 0, $end) . $light . substr($html, $end);
    }

    /**
     * Empty region for content not published yet: in the editor's preview the
     * region script fills it from the draft.
     */
    public static function emptyRegion(string $space, string $path, string $field): string
    {
        $e = static fn (string $v): string => htmlspecialchars($v, ENT_QUOTES | ENT_HTML5, 'UTF-8');

        return '<epic-region data-epic-space="' . $e($space) . '" data-epic-path="' . $e($path)
            . '" data-epic-field="' . $e($field) . '"></epic-region>';
    }

    /** Adds the region path, used by the preview to find the edited content. */
    public static function withPath(string $html, string $path): string
    {
        if (!str_starts_with($html, '<epic-region ')) {
            return $html;
        }
        $attr = ' data-epic-path="' . htmlspecialchars($path, ENT_QUOTES | ENT_HTML5, 'UTF-8') . '"';

        return '<epic-region' . $attr . substr($html, strlen('<epic-region'));
    }

    /** Normalised content path: leading slash, no query, no traversal. */
    public static function path(string $path): ?string
    {
        $path = '/' . ltrim(trim($path), '/');
        if (strlen($path) > 512 || str_contains($path, '..') || str_contains($path, '?') || str_contains($path, '#')
            || preg_match('/[\x00-\x1f\s]/', $path)) {
            return null;
        }

        return $path;
    }

    public const PRODUCTS = '/shopware/products/';
    public const CATEGORIES = '/shopware/categories/';

    /** Same rule as EpicCMS paths (crates/domain/src/text.rs `slugify`). */
    public static function slug(string $value): string
    {
        $ascii = function_exists('iconv') ? (string) @iconv('UTF-8', 'ASCII//TRANSLIT//IGNORE', $value) : $value;
        $slug = strtolower((string) preg_replace('/[^A-Za-z0-9]+/', '-', $ascii));

        return trim($slug, '-');
    }

    /** EpicCMS path of the region shown on a product page. */
    public static function productPath(string $productNumber): ?string
    {
        $slug = self::slug($productNumber);

        return $slug === '' ? null : self::PRODUCTS . $slug;
    }

    /** EpicCMS path of the region shown on a category page. */
    public static function categoryPath(string $categoryId): ?string
    {
        return preg_match('/^[0-9a-f]{32}$/i', $categoryId) ? self::CATEGORIES . strtolower($categoryId) : null;
    }

    /** A Delivery URL of the render endpoint. */
    public static function renderUrl(string $cms, string $space, string $path, ?string $locale, string $field, bool $theme): string
    {
        $query = ['slug' => $path, 'field' => $field];
        if ($locale !== null && $locale !== '') {
            $query['locale'] = $locale;
        }
        if (!$theme) {
            $query['theme'] = '0';
        }

        return rtrim($cms, '/') . '/delivery/v1/' . rawurlencode($space) . '/render?' . http_build_query($query, '', '&', PHP_QUERY_RFC3986);
    }

    /** CMS origin (scheme://host[:port]) for frame-ancestors, or null if invalid. */
    public static function origin(string $url): ?string
    {
        $p = parse_url($url);
        if (!is_array($p) || !isset($p['scheme'], $p['host']) || !in_array($p['scheme'], ['http', 'https'], true)) {
            return null;
        }
        if (!preg_match('/^[A-Za-z0-9.-]+$/', $p['host'])) {
            return null;
        }

        return $p['scheme'] . '://' . $p['host'] . (isset($p['port']) ? ':' . $p['port'] : '');
    }
}
