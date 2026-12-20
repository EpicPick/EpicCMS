<?php
if (!defined('_PS_VERSION_')) {
    exit;
}

class EpiccmsPreviewModuleFrontController extends ModuleFrontController
{
    public function initContent()
    {
        parent::initContent();
        $origin = (string) Configuration::get('EPICCMS_PUBLIC');
        if (!Tools::getValue('epic_preview') || !preg_match('~^https?://[a-zA-Z0-9.-]+(:[0-9]+)?$~D', $origin)) {
            http_response_code(404);
            exit;
        }
        header_remove('X-Frame-Options');
        header('Content-Security-Policy: frame-ancestors ' . $origin);
        header('Cache-Control: no-store, private');
        header('X-Robots-Tag: noindex');
        $this->context->smarty->assign('epicRegion', $this->module->region((string) Tools::getValue('path', '/'), true, (string) Tools::getValue('locale')));
        $this->setTemplate('module:epiccms/views/templates/front/preview.tpl');
    }
}
