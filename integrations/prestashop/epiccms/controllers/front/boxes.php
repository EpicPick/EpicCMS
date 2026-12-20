<?php
if (!defined('_PS_VERSION_')) {
    exit;
}

class EpiccmsBoxesModuleFrontController extends ModuleFrontController
{
    public function postProcess()
    {
        header('Content-Type: application/json');
        header('Cache-Control: no-store');
        $items = json_decode(file_get_contents('php://input', false, null, 0, 4096), true, 5);
        if ($_SERVER['REQUEST_METHOD'] !== 'POST' || !is_array($items) || count($items) > 4) {
            http_response_code(400);
            exit('{}');
        }
        $this->initContent();
        exit(json_encode((object) $this->module->boxes($items), JSON_THROW_ON_ERROR));
    }
}
