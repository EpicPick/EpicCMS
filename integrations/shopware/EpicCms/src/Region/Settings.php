<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Region;

use Shopware\Core\System\SystemConfig\SystemConfigService;

/** Plugin configuration, per sales channel (Settings → Extensions → EpicCMS). */
final class Settings
{
    private const PREFIX = 'EpicCms.config.';

    public function __construct(private readonly SystemConfigService $config)
    {
    }

    public function cmsUrl(?string $salesChannelId): string
    {
        return rtrim(trim((string) $this->config->get(self::PREFIX . 'cmsUrl', $salesChannelId)), '/');
    }

    /**
     * CMS URL as browsers reach it (preview script, frame-ancestors). Differs from
     * cmsUrl when the shop reaches the CMS through an internal address.
     */
    public function publicCmsUrl(?string $salesChannelId): string
    {
        $url = rtrim(trim((string) $this->config->get(self::PREFIX . 'cmsPublicUrl', $salesChannelId)), '/');

        return $url !== '' ? $url : $this->cmsUrl($salesChannelId);
    }

    public function space(?string $salesChannelId): string
    {
        return trim((string) $this->config->get(self::PREFIX . 'space', $salesChannelId));
    }

    /** Delivery token (read-only, published content). Never sent to the browser. */
    public function deliveryToken(?string $salesChannelId): string
    {
        return trim((string) $this->config->get(self::PREFIX . 'deliveryToken', $salesChannelId));
    }

    public function webhookSecret(?string $salesChannelId): string
    {
        return trim((string) $this->config->get(self::PREFIX . 'webhookSecret', $salesChannelId));
    }

    public function applyTheme(?string $salesChannelId): bool
    {
        return (bool) $this->config->get(self::PREFIX . 'applyTheme', $salesChannelId);
    }

    public function cacheTtl(?string $salesChannelId): int
    {
        $ttl = (int) ($this->config->get(self::PREFIX . 'cacheTtl', $salesChannelId) ?? 300);

        return max(0, min($ttl, 86400));
    }

    /**
     * EpicCMS locale for a storefront locale, from lines such as `de-DE=de-DE`.
     * Without a mapping, the storefront locale is used as is.
     */
    public function locale(?string $salesChannelId, ?string $storefront): ?string
    {
        if ($storefront === null || $storefront === '') {
            return null;
        }
        $map = (string) $this->config->get(self::PREFIX . 'localeMap', $salesChannelId);
        foreach (preg_split('/\R/', $map) ?: [] as $line) {
            [$from, $to] = array_pad(array_map('trim', explode('=', $line, 2)), 2, '');
            if ($from !== '' && strcasecmp($from, $storefront) === 0) {
                return $to !== '' ? $to : null;
            }
        }

        return $storefront;
    }

    /** Creates and updates Shopware landing pages from published EpicCMS pages. */
    public function syncPages(?string $salesChannelId): bool
    {
        return (bool) $this->config->get(self::PREFIX . 'syncPages', $salesChannelId);
    }

    /** Only EpicCMS paths under this prefix become landing pages (default: all). */
    public function syncPrefix(?string $salesChannelId): string
    {
        $prefix = trim((string) $this->config->get(self::PREFIX . 'syncPrefix', $salesChannelId));

        return $prefix === '' ? '/' : '/' . trim($prefix, '/') . ($prefix === '/' ? '' : '/');
    }

    /** EpicCMS content type synchronised as landing pages. */
    public function syncType(?string $salesChannelId): string
    {
        $type = trim((string) $this->config->get(self::PREFIX . 'syncType', $salesChannelId));

        return preg_match('/^[a-z][a-z0-9_]{0,63}$/', $type) ? $type : 'page';
    }

    public function configured(?string $salesChannelId): bool
    {
        return $this->cmsUrl($salesChannelId) !== '' && $this->space($salesChannelId) !== ''
            && $this->deliveryToken($salesChannelId) !== '';
    }
}
