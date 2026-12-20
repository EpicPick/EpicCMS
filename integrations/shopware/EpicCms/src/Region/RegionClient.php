<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Region;

use Psr\Log\LoggerInterface;
use Symfony\Contracts\Cache\ItemInterface;
use Symfony\Contracts\Cache\TagAwareCacheInterface;
use Symfony\Contracts\HttpClient\HttpClientInterface;

/**
 * Fetches rendered regions from the EpicCMS Delivery API, server-side only.
 * Responses are cached (tag `epiccms`, cleared by the signed webhook); when the CMS
 * does not answer, the last good copy is served. After a failure (network, timeout,
 * 429 or 5xx) no request is sent for PAUSE seconds, so a storefront page does not wait
 * for each expired fragment; the signed webhook, sent by a reachable CMS, lifts the pause.
 */
final class RegionClient
{
    public const TAG = 'epiccms';
    private const PATHS = 'epiccms-paths';
    public const PAUSE = 30;
    private const PAUSE_TAG = 'epiccms-pause';
    private const NOT_PUBLISHED = "\0none";

    public function __construct(
        private readonly HttpClientInterface $http,
        private readonly TagAwareCacheInterface $cache,
        private readonly Settings $settings,
        private readonly LoggerInterface $logger,
    ) {
    }

    /** Tag absent regions too: the first publication must evict a cached 404. */
    public static function tags(string $path, ?string $html): array
    {
        $tags = [self::TAG, self::pathTag($path)];
        if (preg_match('/^<epic-region [^>]*data-epic-content="([0-9a-f-]{36})"/', $html ?? '', $match)) {
            $tags[] = 'epiccms-' . $match[1];
        }

        return $tags;
    }

    private static function pathTag(string $path): string
    {
        return 'epiccms-path-' . hash('sha256', $path);
    }

    public static function invalidationTags(?string $id, ?string $path): array
    {
        if (!preg_match('/^[0-9a-f-]{36}$/D', $id ?? '') || !$path || $path === '/globals/theme') {
            return [self::TAG, self::PAUSE_TAG];
        }
        $tags = ['epiccms-' . $id, self::pathTag($path), self::PAUSE_TAG];
        if (str_starts_with($path, '/shopware/')) {
            $tags[] = self::PATHS;
        }

        return $tags;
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
        $key = 'epiccms_region_v2_' . hash('sha256', $salesChannelId . '|' . $url);
        $ttl = $this->settings->cacheTtl($salesChannelId);
        try {
            $html = $ttl === 0
                ? $this->fetch($salesChannelId, $url)
                : $this->cache->get($key, function (ItemInterface $item) use ($salesChannelId, $url, $ttl, $key, $path): string {
                    $item->expiresAfter($ttl);
                    $html = $this->fetch($salesChannelId, $url);
                    $tags = self::tags($path, $html);
                    $item->tag($tags);
                    // Keep a fallback past expiry, but never past a withdrawal.
                    $this->cache->delete($key . '_stale');
                    $this->cache->get($key . '_stale', function (ItemInterface $stale) use ($tags, $html): string {
                        $stale->tag($tags);
                        return $html;
                    });

                    return $html;
                });
        } catch (\Throwable $e) {
            // never the token or the URL query: only the status
            $this->logger->warning('EpicCMS region unavailable', ['path' => $path, 'error' => $e->getMessage()]);
            $html = $this->cache->get($key . '_stale', fn (ItemInterface $i): string => self::NOT_PUBLISHED);
        }

        return $html === self::NOT_PUBLISHED ? null : $html;
    }

    /**
     * Published paths under `/shopware/` (product and category regions), cached like
     * regions: a product page asks for its region only when one exists.
     *
     * @return array<string, true>
     */
    public function shopPaths(?string $salesChannelId, ?string $locale): array
    {
        if (!$this->settings->configured($salesChannelId)) {
            return [];
        }
        $key = 'epiccms_paths_v2_' . hash('sha256', ($salesChannelId ?? '-') . '|' . ($locale ?? '-') . '|' . $this->settings->space($salesChannelId) . '|' . $this->settings->cmsUrl($salesChannelId));
        $ttl = max(30, $this->settings->cacheTtl($salesChannelId));
        try {
            return $this->cache->get($key, function (ItemInterface $item) use ($salesChannelId, $locale, $ttl, $key): array {
                $item->expiresAfter($ttl);
                $item->tag([self::TAG, self::PATHS]);
                $paths = [];
                $cursor = null;
                for ($page = 0; $page < 100; ++$page) {
                    $query = ['path' => '/shopware/', 'limit' => '100'];
                    if ($locale !== null && $locale !== '') {
                        $query['locale'] = $locale;
                    }
                    if ($cursor !== null) {
                        $query['cursor'] = $cursor;
                    }
                    $res = $this->json($salesChannelId, '/contents', $query) ?? [];
                    foreach ($res['data'] ?? [] as $content) {
                        if (is_string($content['path'] ?? null)) {
                            $paths[$content['path']] = true;
                        }
                    }
                    $cursor = $res['nextCursor'] ?? null;
                    if (!is_string($cursor) || $cursor === '') {
                        break;
                    }
                }
                // Same fallback as the regions: their stale copies stay reachable.
                $this->cache->delete($key . '_stale');
                $this->cache->get($key . '_stale', function (ItemInterface $stale) use ($paths): array {
                    $stale->tag([self::TAG, self::PATHS]);

                    return $paths;
                });

                return $paths;
            });
        } catch (\Throwable $e) {
            $this->logger->warning('EpicCMS shop regions unavailable', ['error' => $e->getMessage()]);

            return $this->cache->get($key . '_stale', fn (ItemInterface $i): array => []);
        }
    }

    /**
     * A Delivery API JSON response (`data`), or null on 404. Never cached: used by the
     * page synchronisation, which runs from the webhook, the CLI or a scheduled task.
     *
     * @param array<string, string> $query
     */
    public function json(?string $salesChannelId, string $path, array $query = []): ?array
    {
        if (!$this->settings->configured($salesChannelId)) {
            return null;
        }
        $url = rtrim($this->settings->cmsUrl($salesChannelId), '/') . '/delivery/v1/'
            . rawurlencode($this->settings->space($salesChannelId)) . $path
            . ($query === [] ? '' : '?' . http_build_query($query, '', '&', PHP_QUERY_RFC3986));
        [$status, $content] = $this->send($salesChannelId, $url, 'application/json', 5);
        if ($status === 404) {
            return null;
        }
        if ($status !== 200) {
            throw new \RuntimeException('EpicCMS answered HTTP ' . $status);
        }
        $body = json_decode($content, true, 64, JSON_THROW_ON_ERROR);

        return is_array($body) ? $body : null;
    }

    private function fetch(?string $salesChannelId, string $url): string
    {
        [$status, $html] = $this->send($salesChannelId, $url, 'text/html', 3);
        if ($status === 404) {
            return self::NOT_PUBLISHED;
        }
        if ($status !== 200) {
            throw new \RuntimeException('EpicCMS answered HTTP ' . $status);
        }
        if (!str_starts_with($html, '<epic-region ') || strlen($html) > 2_000_000) {
            throw new \RuntimeException('unexpected EpicCMS response');
        }

        return $html;
    }

    /**
     * One Delivery request, refused while paused; a failure starts the pause.
     *
     * @return array{int, string} status and body (empty unless 200)
     */
    private function send(?string $salesChannelId, string $url, string $accept, int $timeout): array
    {
        if ($this->pausedUntil($salesChannelId) > time()) {
            throw new \RuntimeException('EpicCMS paused after a failure');
        }
        try {
            $res = $this->http->request('GET', $url, [
                'headers' => [
                    'Authorization' => 'Bearer ' . $this->settings->deliveryToken($salesChannelId),
                    'Accept' => $accept,
                ],
                'timeout' => $timeout,
                'max_redirects' => 0,
            ]);
            $status = $res->getStatusCode();
            if (self::unavailable($status)) {
                throw new \RuntimeException('EpicCMS answered HTTP ' . $status);
            }

            return [$status, $status === 200 ? $res->getContent() : ''];
        } catch (\Throwable $e) {
            $key = $this->pauseKey($salesChannelId);
            $this->cache->delete($key);
            $this->cache->get($key, function (ItemInterface $item): int {
                $item->expiresAfter(self::PAUSE);
                $item->tag([self::PAUSE_TAG]);

                return time() + self::PAUSE;
            });

            throw $e;
        }
    }

    /** Statuses after which Delivery is left alone for a while (not 4xx: those are answers). */
    public static function unavailable(int $status): bool
    {
        return $status === 429 || $status >= 500;
    }

    private function pausedUntil(?string $salesChannelId): int
    {
        return (int) $this->cache->get($this->pauseKey($salesChannelId), function (ItemInterface $item): int {
            $item->expiresAfter(self::PAUSE);
            $item->tag([self::PAUSE_TAG]);

            return 0;
        });
    }

    /** One pause per EpicCMS server, shared by the sales channels that use it. */
    private function pauseKey(?string $salesChannelId): string
    {
        return 'epiccms_pause_' . hash('sha256', $this->settings->cmsUrl($salesChannelId));
    }
}
