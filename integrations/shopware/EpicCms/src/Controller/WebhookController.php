<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Controller;

use EpicPick\EpicCms\Region\RegionClient;
use EpicPick\EpicCms\Region\Settings;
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
        $secret = $this->settings->webhookSecret(null);
        if (!Signature::verify($secret, $request->headers->get('epic-signature'), $body)) {
            return new Response('', Response::HTTP_UNAUTHORIZED);
        }
        $this->cache->invalidateTags([RegionClient::TAG]);
        $this->invalidator?->invalidate([RegionClient::TAG], true);

        return new Response('', Response::HTTP_NO_CONTENT);
    }
}
