<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Controller;

use EpicPick\EpicCms\Region\RegionClient;
use EpicPick\EpicCms\Region\Settings;
use EpicPick\EpicCms\Sync\PageSync;
use Psr\Log\LoggerInterface;
use Shopware\Core\Framework\Context;
use Shopware\Core\PlatformRequest;
use Shopware\Core\System\SalesChannel\SalesChannelContext;
use EpicPick\EpicCms\Webhook\Signature;
use Shopware\Core\Framework\Adapter\Cache\CacheInvalidator;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\Response;
use Symfony\Component\Routing\Attribute\Route;
use Symfony\Contracts\Cache\TagAwareCacheInterface;

/**
 * Signed EpicCMS webhook (content.published, content.unpublished): clears the cached
 * regions and the storefront pages that contain one.
 */
#[Route(defaults: ['_routeScope' => ['storefront']])]
final class WebhookController
{
    public function __construct(
        private readonly Settings $settings,
        private readonly TagAwareCacheInterface $cache,
        private readonly PageSync $pages,
        private readonly LoggerInterface $logger,
        private readonly ?CacheInvalidator $invalidator = null,
    ) {
    }

    #[Route(path: '/epiccms/webhook', name: 'frontend.epiccms.webhook', methods: ['POST'], defaults: ['csrf_protected' => false, '_httpCache' => false])]
    public function __invoke(Request $request): Response
    {
        $body = $request->getContent();
        if (strlen($body) > 65536) {
            return new Response('', Response::HTTP_REQUEST_ENTITY_TOO_LARGE);
        }
        // The secret of the webhook created in EpicCMS (Paramètres → Webhooks).
        $context = $request->attributes->get(PlatformRequest::ATTRIBUTE_SALES_CHANNEL_CONTEXT_OBJECT);
        $secret = $this->settings->webhookSecret($context instanceof SalesChannelContext ? $context->getSalesChannelId() : null);
        if (!Signature::verify($secret, $request->headers->get('epic-signature'), $body)) {
            return new Response('', Response::HTTP_UNAUTHORIZED);
        }
        // a published or withdrawn page also creates, updates or deactivates its landing page
        $event = json_decode($body, true);
        $type = is_array($event) ? ($event['type'] ?? null) : null;
        $contentId = is_array($event) ? ($event['data']['contentId'] ?? null) : null;
        $path = $event['data']['path'] ?? null;
        $tags = RegionClient::invalidationTags(is_string($contentId) ? $contentId : null, is_string($path) ? $path : null);
        $this->cache->invalidateTags($tags);
        $this->invalidator?->invalidate($tags, true);
        if (in_array($type, ['content.published', 'content.unpublished', 'content.archived'], true) && is_string($contentId)) {
            try {
                $this->pages->syncContent($contentId, Context::createDefaultContext());
            } catch (\Throwable $e) {
                // the hourly task will retry; the webhook itself succeeded
                $this->logger->warning('EpicCMS page sync failed', ['contentId' => $contentId, 'error' => $e->getMessage()]);
            }
        }

        return new Response('', Response::HTTP_NO_CONTENT);
    }
}
