<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Subscriber;

use EpicPick\EpicCms\Region\Markup;
use EpicPick\EpicCms\Region\Settings;
use Shopware\Core\PlatformRequest;
use Shopware\Core\System\SalesChannel\SalesChannelContext;
use Symfony\Component\EventDispatcher\EventSubscriberInterface;
use Symfony\Component\HttpKernel\Event\ResponseEvent;
use Symfony\Component\HttpKernel\KernelEvents;

/**
 * Lets the EpicCMS editor frame storefront pages opened with `?epic_preview=…`:
 * only the configured CMS origin may frame them, and they are never cached.
 */
final class PreviewSubscriber implements EventSubscriberInterface
{
    public function __construct(private readonly Settings $settings)
    {
    }

    public static function getSubscribedEvents(): array
    {
        return [KernelEvents::RESPONSE => ['onResponse', -10]];
    }

    public function onResponse(ResponseEvent $event): void
    {
        $request = $event->getRequest();
        if (!$event->isMainRequest() || !$request->query->has('epic_preview')) {
            return;
        }
        $context = $request->attributes->get(PlatformRequest::ATTRIBUTE_SALES_CHANNEL_CONTEXT_OBJECT);
        $channel = $context instanceof SalesChannelContext ? $context->getSalesChannelId() : null;
        $origin = Markup::origin($this->settings->publicCmsUrl($channel));
        if ($origin === null) {
            return;
        }
        $headers = $event->getResponse()->headers;
        $headers->remove('X-Frame-Options');
        $csp = (string) $headers->get('Content-Security-Policy', '');
        $csp = trim(preg_replace('/(^|;)\s*frame-ancestors[^;]*/i', '$1', $csp) ?? '', "; \t");
        $headers->set('Content-Security-Policy', ltrim($csp . "; frame-ancestors 'self' " . $origin, '; '));
        $headers->set('Cache-Control', 'no-store, private');
        $headers->set('X-Robots-Tag', 'noindex');
    }
}
