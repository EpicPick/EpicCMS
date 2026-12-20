<?php
// Module ZIP for the PrestaShop module manager: php package.php /tmp/epiccms.zip
// Only runtime files: no tests, no packaging script, no repository files.
if (PHP_SAPI !== 'cli' || $argc !== 2) {
    exit(1);
}
$zip = new ZipArchive();
if ($zip->open($argv[1], ZipArchive::CREATE | ZipArchive::OVERWRITE) !== true) {
    throw new RuntimeException('Cannot open archive');
}
$files = 0;
foreach (new RecursiveIteratorIterator(new RecursiveDirectoryIterator(__DIR__, FilesystemIterator::SKIP_DOTS)) as $file) {
    $path = str_replace('\\', '/', substr($file->getPathname(), strlen(__DIR__) + 1));
    if ($file->isLink() || !preg_match('~^(?:epiccms\.php|logo\.png|README\.md|(?:controllers/front|src)/[\w-]+\.php|upgrade/upgrade-\d+\.\d+\.\d+\.php|views/templates/front/[\w-]+\.tpl)$~D', $path)) {
        continue;
    }
    if (!$zip->addFile($file->getPathname(), 'epiccms/' . $path)) {
        throw new RuntimeException('Cannot add ' . $path);
    }
    ++$files;
}
if ($files === 0 || !$zip->close()) {
    throw new RuntimeException('Cannot write archive');
}
echo "$files files\n";
