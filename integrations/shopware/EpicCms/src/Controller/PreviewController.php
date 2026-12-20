<?php declare(strict_types=1);

namespace EpicPick\EpicCms\Controller;

use EpicPick\EpicCms\Region\Markup;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Criteria;
use Shopware\Core\Framework\DataAbstractionLayer\Search\Filter\ContainsFilter;
use Shopware\Core\System\SalesChannel\Entity\SalesChannelRepository;
use Shopware\Core\System\SalesChannel\SalesChannelContext;
use Shopware\Storefront\Controller\StorefrontController;
use Shopware\Storefront\Page\GenericPageLoaderInterface;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\Response;
use Symfony\Component\Routing\Attribute\Route;

/**
 * Preview URL to declare in EpicCMS: `https://shop/epiccms/preview`. The editor adds
 * `epic_preview`, `path` and `locale`; any content, draft included, is shown inside the
 * shop's header and footer. Outside the editor the route does not exist.
 */
#[Route(defaults: ['_routeScope' => ['storefront']])]
final class PreviewController extends StorefrontController
{
    public function __construct(
        private readonly GenericPageLoaderInterface $pages,
        private readonly SalesChannelRepository $products,
    ) {
    }

    #[Route(path: '/epiccms/preview', name: 'frontend.epiccms.preview', methods: ['GET'], defaults: ['_httpCache' => false])]
    public function preview(Request $request, SalesChannelContext $context): Response
    {
        $path = Markup::path((string) $request->query->get('path', '/'));
        if (!$request->query->has('epic_preview') || $path === null) {
            throw $this->createNotFoundException();
        }
        $locale = (string) $request->query->get('locale', '');
        // product and category regions are previewed on the real product or category page
        $query = ['epic_preview' => (string) $request->query->get('epic_preview'), 'path' => $path, 'locale' => $locale];
        if (str_starts_with($path, Markup::PRODUCTS)) {
            $productId = $this->productId(substr($path, strlen(Markup::PRODUCTS)), $context);
            if ($productId !== null) {
                return $this->redirectToRoute('frontend.detail.page', ['productId' => $productId] + $query);
            }
        }
        if (str_starts_with($path, Markup::CATEGORIES)) {
            $categoryId = substr($path, strlen(Markup::CATEGORIES));
            if (preg_match('/^[0-9a-f]{32}$/', $categoryId)) {
                return $this->redirectToRoute('frontend.navigation.page', ['navigationId' => $categoryId] + $query);
            }
        }

        return $this->renderStorefront('@EpicCms/storefront/page/epiccms/preview.html.twig', [
            'page' => $this->pages->load($request, $context),
            'epicPath' => $path,
            'epicLocale' => preg_match('/^[A-Za-z]{2,3}(-[A-Za-z0-9]{2,8})*$/', $locale) ? $locale : null,
        ]);
    }

    /** Product whose number has this EpicCMS slug (`SW-10007.1` → `sw-10007-1`). */
    private function productId(string $slug, SalesChannelContext $context): ?string
    {
        if (!preg_match('/^[a-z0-9]+(-[a-z0-9]+)*$/', $slug)) {
            return null;
        }
        $criteria = (new Criteria())->setLimit(100);
        $criteria->addFilter(new ContainsFilter('productNumber', explode('-', $slug)[0]));
        foreach ($this->products->search($criteria, $context)->getEntities() as $product) {
            if (Markup::slug((string) $product->getProductNumber()) === $slug) {
                return $product->getId();
            }
        }

        return null;
    }
}
