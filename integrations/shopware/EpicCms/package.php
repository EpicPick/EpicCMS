<?php declare(strict_types=1);
// Run in the target Shopware installation after bin/build-administration.sh.
if (PHP_SAPI !== 'cli' || $argc !== 2) {
    exit(1);
}
$zip = new ZipArchive();
if ($zip->open($argv[1], ZipArchive::CREATE | ZipArchive::OVERWRITE) !== true) {
    throw new RuntimeException('Cannot open archive');
}
$zip->addFile(__DIR__ . '/composer.json', 'EpicCms/composer.json');
$zip->addFile(__DIR__ . '/src/Resources/config/plugin.png', 'EpicCms/src/Resources/config/plugin.png');
$compiled = false;
foreach (new RecursiveIteratorIterator(new RecursiveDirectoryIterator(__DIR__ . '/src', FilesystemIterator::SKIP_DOTS)) as $file) {
    $path = str_replace('\\', '/', substr($file->getPathname(), strlen(__DIR__) + 1));
    if ($file->isLink() || !preg_match('~^src/(?:[\w/]+\.php|Resources/(?:config/[\w-]+\.xml|views/[\w/-]+\.html\.twig|app/administration/src/[\w/-]+\.(?:js|json)|public/administration/(?:\.vite/manifest\.json|[\w/-]+\.(?:js|css))))$~D', $path)) {
        continue;
    }
    if (str_starts_with($path, 'src/Resources/public/') && str_ends_with($path, '.js')) {
        $compiled = true;
    }
    if (!$zip->addFile($file->getPathname(), 'EpicCms/' . $path)) {
        throw new RuntimeException('Cannot add ' . $path);
    }
}
if (!$compiled) {
    $zip->unchangeAll();
    throw new RuntimeException('Build the Shopware administration first');
}
if (!$zip->close()) {
    throw new RuntimeException('Cannot write archive');
}
