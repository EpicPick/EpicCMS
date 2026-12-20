<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Sync;

/**
 * Pure mapping from a published EpicCMS content to a Shopware landing page.
 * No Shopware dependency: covered by tests/run.php.
 */
final class PagePlan
{
    /** Deterministic Shopware id (32 hex) for an EpicCMS content and a purpose. */
    public static function id(string $purpose, string $contentId): string
    {
        return md5('epiccms:' . $purpose . ':' . strtolower($contentId));
    }

    /** True when the content path is under the prefix and not a global. */
    public static function eligible(string $path, string $prefix): bool
    {
        if ($path === '' || $path[0] !== '/' || str_starts_with($path, '/globals/') || str_starts_with($path, '/shopware/')) {
            return false;
        }

        return $prefix === '/' || str_starts_with($path . '/', $prefix);
    }

    /** Shopware SEO path for an EpicCMS path: same segments, no leading slash; home is skipped. */
    public static function seoPath(string $path): ?string
    {
        $seo = trim($path, '/');
        if ($seo === '' || strlen($seo) > 750 || preg_match('/[\x00-\x20?#]|\.\./', $seo)) {
            return null;
        }

        return $seo;
    }

    /**
     * Landing page translation of one language.
     *
     * @param array<string, mixed> $content Delivery API `data` of the content
     *
     * @return array{name: string, url: string, metaTitle: ?string, metaDescription: ?string}
     */
    public static function translation(array $content): array
    {
        $seo = is_array($content['seo'] ?? null) ? $content['seo'] : [];
        $fields = is_array($content['content'] ?? null) ? $content['content'] : [];
        $name = self::text($content['name'] ?? null) ?? self::text($fields['title'] ?? null) ?? 'EpicCMS';

        return [
            'name' => mb_substr($name, 0, 255),
            'url' => (string) self::seoPath((string) ($content['path'] ?? '')),
            'metaTitle' => self::limit(self::text($seo['title'] ?? null) ?? self::text($fields['title'] ?? null), 255),
            'metaDescription' => self::limit(self::text($seo['description'] ?? null), 255),
        ];
    }

    /**
     * Shopping Experiences layout: one section, one « EpicCMS region » block.
     *
     * @param array<string, string> $pathByLanguage languageId => EpicCMS path
     *
     * @return array<string, mixed>
     */
    public static function layout(string $contentId, string $name, array $pathByLanguage, string $defaultLanguage): array
    {
        $default = $pathByLanguage[$defaultLanguage] ?? (string) reset($pathByLanguage);
        $slotTranslations = [];
        foreach ($pathByLanguage as $languageId => $path) {
            $slotTranslations[$languageId] = ['config' => [
                'path' => ['source' => 'static', 'value' => $path],
                'field' => ['source' => 'static', 'value' => 'body'],
            ]];
        }
        $slotTranslations[$defaultLanguage] ??= ['config' => [
            'path' => ['source' => 'static', 'value' => $default],
            'field' => ['source' => 'static', 'value' => 'body'],
        ]];

        return [
            'id' => self::id('cms-page', $contentId),
            'name' => mb_substr('EpicCMS – ' . $name, 0, 255),
            'type' => 'landingpage',
            'locked' => true,
            'sections' => [[
                'id' => self::id('cms-section', $contentId),
                'position' => 0,
                'type' => 'default',
                'sizingMode' => 'full_width',
                'blocks' => [[
                    'id' => self::id('cms-block', $contentId),
                    'position' => 0,
                    'type' => 'epic-region',
                    'sectionPosition' => 'main',
                    'marginTop' => '0',
                    'marginBottom' => '0',
                    'slots' => [[
                        'id' => self::id('cms-slot', $contentId),
                        'type' => 'epic-region',
                        'slot' => 'content',
                        'translations' => $slotTranslations,
                    ]],
                ]],
            ]],
        ];
    }

    private static function text(mixed $v): ?string
    {
        return is_string($v) && trim($v) !== '' ? trim($v) : null;
    }

    private static function limit(?string $v, int $max): ?string
    {
        return $v === null ? null : mb_substr($v, 0, $max);
    }
}
