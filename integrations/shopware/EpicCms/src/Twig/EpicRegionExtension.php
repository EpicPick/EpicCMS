<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Twig;

use EpicPick\EpicCms\Region\Markup;
use EpicPick\EpicCms\Region\RegionClient;
use EpicPick\EpicCms\Region\Settings;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Criteria;
use Shopware\Core\PlatformRequest;
use Shopware\Core\SalesChannelRequest;
use Shopware\Core\System\SalesChannel\Entity\SalesChannelRepository;
use Shopware\Core\System\SalesChannel\SalesChannelContext;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\RequestStack;
use Twig\Environment;
use Twig\Extension\AbstractExtension;
use Twig\Markup as TwigMarkup;
use Twig\TwigFunction;

/**
 * `{{ epic_region('/promo/noel') }}` in any storefront template, and the
 * « Région EpicCMS » element of Shopping Experiences.
 */
final class EpicRegionExtension extends AbstractExtension
{
    private bool $scriptAdded = false;

    public function __construct(
        private readonly RegionClient $client,
        private readonly Settings $settings,
        private readonly RequestStack $requests,
        private readonly SalesChannelRepository $products,
        private readonly ?object $cacheTags = null,
    ) {
    }

    public function getFunctions(): array
    {
        return [
            new TwigFunction('epic_region', $this->render(...), ['needs_environment' => true, 'is_safe' => ['html']]),
            new TwigFunction('epic_product_region', $this->product(...), ['needs_environment' => true, 'is_safe' => ['html']]),
            new TwigFunction('epic_category_region', $this->category(...), ['needs_environment' => true, 'is_safe' => ['html']]),
        ];
    }

    /** Region of a product page: `/shopware/products/{product number}`, when one exists. */
    public function product(Environment $twig, mixed $product): TwigMarkup
    {
        $number = is_object($product) && method_exists($product, 'getProductNumber') ? (string) $product->getProductNumber() : '';

        return $this->shopRegion($twig, Markup::productPath($number), 'product');
    }

    /** Region of a category page: `/shopware/categories/{category id}`, when one exists. */
    public function category(Environment $twig, ?string $categoryId): TwigMarkup
    {
        return $this->shopRegion($twig, Markup::categoryPath((string) $categoryId), 'category');
    }

    private function shopRegion(Environment $twig, ?string $path, string $kind): TwigMarkup
    {
        if ($path === null) {
            return new TwigMarkup('', 'UTF-8');
        }
        $request = $this->requests->getMainRequest();
        $context = $request?->attributes->get(PlatformRequest::ATTRIBUTE_SALES_CHANNEL_CONTEXT_OBJECT);
        $channel = $context instanceof SalesChannelContext ? $context->getSalesChannelId() : null;
        $editing = $request instanceof Request && $request->query->has('epic_preview')
            && Markup::path((string) $request->query->get('path', '')) === $path;
        if (!$editing) {
            $locale = $this->settings->locale($channel, $request?->attributes->get(SalesChannelRequest::ATTRIBUTE_DOMAIN_LOCALE));
            if (!isset($this->client->shopPaths($channel, $locale)[$path])) {
                return new TwigMarkup('', 'UTF-8');
            }
        }
        $options = $editing && $request->query->get('locale') ? ['locale' => (string) $request->query->get('locale')] : [];
        $html = (string) $this->render($twig, $path, $options);

        return new TwigMarkup($html === '' ? '' : '<div class="epiccms-' . $kind . '-region">' . $html . '</div>', 'UTF-8');
    }

    /** @param array{field?: string, locale?: string} $options */
    public function render(Environment $twig, string $path, array $options = []): TwigMarkup
    {
        $request = $this->requests->getMainRequest();
        $context = $request?->attributes->get(PlatformRequest::ATTRIBUTE_SALES_CHANNEL_CONTEXT_OBJECT);
        $channel = $context instanceof SalesChannelContext ? $context->getSalesChannelId() : null;
        $path = Markup::path($path);
        $field = (string) ($options['field'] ?? 'body');
        if ($path === null || !$this->settings->configured($channel)) {
            return new TwigMarkup('', 'UTF-8');
        }
        $locale = $options['locale'] ?? $this->settings->locale(
            $channel,
            $request?->attributes->get(SalesChannelRequest::ATTRIBUTE_DOMAIN_LOCALE),
        );
        // lets the signed webhook clear Shopware's HTTP cache for these pages:
        // CacheTagCollector::addTag() in 6.7, CacheTagCollection::add() in 6.6
        if ($this->cacheTags !== null && method_exists($this->cacheTags, 'addTag')) {
            $this->cacheTags->addTag(RegionClient::TAG);
        } elseif ($this->cacheTags !== null && method_exists($this->cacheTags, 'add')) {
            $this->cacheTags->add(RegionClient::TAG);
        }
        $html = $this->client->region($channel, $path, $locale, $field);
        $preview = $request instanceof Request && $request->query->has('epic_preview');
        if ($html === null) {
            $html = $preview ? Markup::emptyRegion($this->settings->space($channel), $path, $field) : '';
        } else {
            $html = Markup::withPath($html, $path);
            if ($context instanceof SalesChannelContext) {
                $html = Markup::withSlots($html, $this->boxes($twig, $html, $context));
            }
        }
        if ($html !== '' && !$this->scriptAdded) {
            $this->scriptAdded = true;
            $src = htmlspecialchars($this->settings->publicCmsUrl($channel) . '/sdk/epic-region.js', ENT_QUOTES, 'UTF-8');
            $html .= '<script type="module" src="' . $src . '"></script>';
        }

        return new TwigMarkup($html, 'UTF-8');
    }

    /** @return array<string, string> slot => product box rendered by the theme */
    private function boxes(Environment $twig, string $html, SalesChannelContext $context): array
    {
        $slots = Markup::productSlots($html);
        if ($slots === []) {
            return [];
        }
        $criteria = new Criteria(array_values(array_unique($slots)));
        $criteria->addAssociation('cover.media');
        $criteria->addAssociation('options.group');
        $found = $this->products->search($criteria, $context)->getEntities();
        $boxes = [];
        foreach ($slots as $slot => $id) {
            $product = $found->get($id);
            if ($product === null) {
                // inactive or not in this sales channel: the CMS fallback link stays
                continue;
            }
            $boxes[$slot] = $twig->render('@EpicCms/storefront/epic-region/product.html.twig', [
                'product' => $product,
                'context' => $context,
            ]);
        }

        return $boxes;
    }
}
