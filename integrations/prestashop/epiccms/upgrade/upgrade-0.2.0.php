<?php
if (!defined('_PS_VERSION_')) {
    exit;
}

/** 0.2.0: product, category and campaign regions, signed webhook. */
function upgrade_module_0_2_0($module)
{
    return $module->registerHook(['displayFooterProduct', 'displayFooterCategory', 'moduleRoutes']);
}
