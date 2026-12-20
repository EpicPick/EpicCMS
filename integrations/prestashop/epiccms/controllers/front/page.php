<?php
if (!defined('_PS_VERSION_')) {
    exit;
}

/** Campaign page published in EpicCMS at /campagnes/{slug}, with its SEO metadata. */
class EpiccmsPageModuleFrontController extends ModuleFrontController
{
    private ?array $epicPage = null;
    private string $epicPath = '';

    public function init()
    {
        parent::init();
        $slug = (string) Tools::getValue('slug');
        $this->epicPath = '/campagnes/' . $slug;
        $this->epicPage = preg_match('~^[a-z0-9_-]+(?:/[a-z0-9_-]+)*$~D', $slug) && strlen($slug) <= 400
            ? $this->module->page($this->epicPath) : null;
    }

    public function initContent()
    {
        parent::initContent();
        if (!$this->epicPage) {
            http_response_code(404);
            $this->setTemplate('errors/404');
            return;
        }
        $this->context->smarty->assign('epicRegion', $this->module->region($this->epicPath, false));
        $this->setTemplate('module:epiccms/views/templates/front/preview.tpl');
    }

    public function getTemplateVarPage()
    {
        $page = parent::getTemplateVarPage();
        if (!$this->epicPage) {
            $page['meta']['robots'] = 'noindex';
            return $page;
        }
        $page['meta']['title'] = $this->epicPage['title'] ?: $page['meta']['title'];
        $page['meta']['description'] = $this->epicPage['description'];
        $page['meta']['robots'] = $this->epicPage['robots'];
        return $page;
    }

    public function getCanonicalURL()
    {
        if (!$this->epicPage) {
            return '';
        }
        return $this->context->link->getModuleLink('epiccms', 'page', ['slug' => substr($this->epicPath, strlen('/campagnes/'))]);
    }
}
