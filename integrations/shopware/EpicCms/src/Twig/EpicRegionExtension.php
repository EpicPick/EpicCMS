<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Twig;

use EpicPick\EpicCms\Region\Markup;
use EpicPick\EpicCms\Region\RegionClient;
use EpicPick\EpicCms\Region\Settings;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Criteria;
use Shopware\Core\Framework\Adapter\Cache\Event\AddCacheTagEvent;
use Symfony\Contracts\EventDispatcher\EventDispatcherInterface;
use Shopware\Core\Content\Product\SalesChannel\ProductAvailableFilter;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Filter\EqualsFilter;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Filter\RangeFilter;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Grouping\FieldGrouping;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Sorting\FieldSorting;
use Shopware\Core\PlatformRequest;
use Shopware\Core\SalesChannelRequest;
use Shopware\Core\System\SalesChannel\Entity\SalesChannelRepository;
use Shopware\Core\System\SalesChannel\SalesChannelContext;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\RequestStack;
use Symfony\Component\Routing\Generator\UrlGeneratorInterface;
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
        private readonly UrlGeneratorInterface $router,
        private readonly EventDispatcherInterface $events,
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
                $this->events->dispatch(new AddCacheTagEvent(...RegionClient::tags($path, null)));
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
        $html = $this->client->region($channel, $path, $locale, $field);
        $this->events->dispatch(new AddCacheTagEvent(...RegionClient::tags($path, $html)));
        $preview = $request instanceof Request && $request->query->has('epic_preview');
        if ($html === null) {
            $html = $preview ? Markup::emptyRegion($this->settings->space($channel), $path, $field) : '';
        } else {
            $html = Markup::withPath($html, $path);
            if ($context instanceof SalesChannelContext) {
                $html = Markup::withSlots($html, $this->boxes($twig, Markup::productSlots($html), Markup::categorySlots($html), $context));
            }
        }
        if ($preview && $html !== '') {
            $endpoint = htmlspecialchars($this->router->generate('frontend.epiccms.boxes'), ENT_QUOTES, 'UTF-8');
            $html = '<epic-region data-epic-boxes="' . $endpoint . '"' . substr($html, strlen('<epic-region'));
        }
        if ($html !== '' && !$this->scriptAdded) {
            $this->scriptAdded = true;
            $src = htmlspecialchars($this->settings->publicCmsUrl($channel) . '/sdk/epic-region.js', ENT_QUOTES, 'UTF-8');
            $html .= '<script type="module" src="' . $src . '"></script>';
        }

        return new TwigMarkup($html, 'UTF-8');
    }

    /** @return array<string, string> slot => product box rendered by the theme */
    public function boxes(Environment $twig, array $slots, array $categories, SalesChannelContext $context): array
    {
        $boxes = [];
        foreach ($categories as $slot => [$id, $limit, $order]) {
            [$field, $direction] = match ($order) {
                'newest' => ['createdAt', 'DESC'],
                'sale' => ['cheapestPrice.percentage', 'DESC'],
                'price-asc' => ['cheapestPrice', 'ASC'],
                'price-desc' => ['cheapestPrice', 'DESC'],
                'name-asc' => ['name', 'ASC'],
                default => ['sales', 'DESC'],
            };
            $criteria = (new Criteria())->setLimit($limit);
            $criteria->addFilter(new ProductAvailableFilter($context->getSalesChannelId()));
            if ($id !== null) {
                $criteria->addFilter(new EqualsFilter('categoriesRo.id', $id));
            }
            if ($order === 'sale') {
                $criteria->addFilter(new RangeFilter('cheapestPrice.percentage', [RangeFilter::GT => 0]));
            }
            $criteria->addGroupField(new FieldGrouping('displayGroup'));
            $criteria->addSorting(new FieldSorting($field, $direction), new FieldSorting('id'));
            $criteria->addAssociation('cover.media')->addAssociation('options.group');
            $cards = '';
            foreach ($this->products->search($criteria, $context)->getEntities() as $product) {
                if ($order === 'sale' && !$product->getCalculatedPrice()->getListPrice()?->getPercentage()) {
                    continue;
                }
                $cards .= '<div class="col">' . $twig->render('@EpicCms/storefront/epic-region/product.html.twig', compact('product', 'context')) . '</div>';
            }
            if ($cards !== '') {
                $boxes[$slot] = '<div class="row row-cols-1 row-cols-sm-2 row-cols-lg-4 g-3">' . $cards . '</div>';
            }
        }
        if ($slots === []) {
            return $boxes;
        }
        $criteria = new Criteria(array_values(array_unique($slots)));
        $criteria->addAssociation('cover.media');
        $criteria->addAssociation('options.group');
        $found = $this->products->search($criteria, $context)->getEntities();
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
