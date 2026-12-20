<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Region;

use Psr\Log\LoggerInterface;
use Symfony\Contracts\Cache\ItemInterface;
use Symfony\Contracts\Cache\TagAwareCacheInterface;
use Symfony\Contracts\HttpClient\HttpClientInterface;

/**
 * Fetches rendered regions from the EpicCMS Delivery API, server-side only.
 * Responses are cached (tag `epiccms`, cleared by the signed webhook); when the CMS
 * does not answer, the last good copy is served.
 */
final class RegionClient
{
    public const TAG = 'epiccms';
    private const NOT_PUBLISHED = "\0none";

    public function __construct(
        private readonly HttpClientInterface $http,
        private readonly TagAwareCacheInterface $cache,
        private readonly Settings $settings,
        private readonly LoggerInterface $logger,
    ) {
    }

    /** HTML of a published content, or null when there is none (or no configuration). */
    public function region(?string $salesChannelId, string $path, ?string $locale, string $field = 'body'): ?string
    {
        if (!$this->settings->configured($salesChannelId) || !preg_match('/^[a-z][a-z0-9_]{0,63}$/', $field)) {
            return null;
        }
        $url = Markup::renderUrl(
            $this->settings->cmsUrl($salesChannelId),
            $this->settings->space($salesChannelId),
            $path,
            $locale,
            $field,
            $this->settings->applyTheme($salesChannelId),
        );
        $key = 'epiccms_region_' . hash('sha256', $url);
        $ttl = $this->settings->cacheTtl($salesChannelId);
        try {
            $html = $ttl === 0
                ? $this->fetch($salesChannelId, $url)
                : $this->cache->get($key, function (ItemInterface $item) use ($salesChannelId, $url, $ttl, $key): string {
                    $item->expiresAfter($ttl);
                    $item->tag([self::TAG]);
                    $html = $this->fetch($salesChannelId, $url);
                    // last good copy, kept when the webhook clears the tag
                    $this->cache->delete($key . '_stale');
                    $this->cache->get($key . '_stale', fn (): string => $html);

                    return $html;
                });
        } catch (\Throwable $e) {
            // never the token or the URL query: only the status
            $this->logger->warning('EpicCMS region unavailable', ['path' => $path, 'error' => $e->getMessage()]);
            $html = $this->cache->get($key . '_stale', fn (ItemInterface $i): string => self::NOT_PUBLISHED);
        }

        return $html === self::NOT_PUBLISHED ? null : $html;
    }

    private function fetch(?string $salesChannelId, string $url): string
    {
        $res = $this->http->request('GET', $url, [
            'headers' => [
                'Authorization' => 'Bearer ' . $this->settings->deliveryToken($salesChannelId),
                'Accept' => 'text/html',
            ],
            'timeout' => 3,
            'max_redirects' => 0,
        ]);
        $status = $res->getStatusCode();
        if ($status === 404) {
            return self::NOT_PUBLISHED;
        }
        if ($status !== 200) {
            throw new \RuntimeException('EpicCMS answered HTTP ' . $status);
        }
        $html = $res->getContent();
        if (!str_starts_with($html, '<epic-region ') || strlen($html) > 2_000_000) {
            throw new \RuntimeException('unexpected EpicCMS response');
        }

        return $html;
    }
}
