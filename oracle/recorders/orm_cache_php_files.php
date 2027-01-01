<?php
// The files that the PhpFilesAdapter of symfony/cache writes for the
// objects of orm_cache_entries.php, for tests/shared_cache_test.rs.
//
// It needs the packages of Composer, in upstream/oracle-vendor:
//   composer install --working-dir=oracle, with the vendor directory of
//   oracle/composer.json.

declare(strict_types=1);

use Doctrine\DBAL\Cache\ArrayResult;
use Doctrine\ORM\Cache;
use Symfony\Component\Cache\Adapter\PhpFilesAdapter;

ini_set('display_errors', 'stderr');
error_reporting(E_ALL);

require (getenv('ORACLE_VENDOR') ?: __DIR__ . '/../../upstream/oracle-vendor') . '/autoload.php';

$phone = new Cache\EntityCacheKey('App\Phone', ['number' => '123', 'country' => 49]);
$date  = new DateTimeImmutable('2026-01-02 03:04:05', new DateTimeZone('Europe/Berlin'));
$values = [
    'entity' => new Cache\EntityCacheEntry('App\User', [
        'id' => 1,
        'name' => 'Ann',
        'since' => $date,
        'group' => new Cache\AssociationCacheEntry('App\Group', ['id' => 7]),
    ]),
    'collection' => new Cache\CollectionCacheEntry(['a' => $phone, 3 => new Cache\EntityCacheKey('App\Phone', ['number' => 'x'])]),
    'association' => new Cache\AssociationCacheEntry('App\Group', ['id' => 7]),
    'query' => new Cache\QueryCacheEntry([['identifier' => $phone, 'associations' => []]], 1767323045.25),
    'timestamp' => new Cache\TimestampCacheEntry(1767323045.25),
    'collection_keys' => new Cache\CollectionCacheEntry([
        new Cache\CollectionCacheKey('App\User', 'phones', ['id' => 1], 'f'),
        new Cache\QueryCacheKey('q', 5, Cache::MODE_REFRESH, new Cache\TimestampCacheKey('t')),
        new Cache\QueryCacheKey('r'),
    ]),
    'results' => ['k' => new ArrayResult(['id', 'name'], [[1, 'Ann'], [2, null]]), 'old' => [['id' => 1]]],
];

$files = [];
foreach ($values as $name => $value) {
    $directory = sys_get_temp_dir() . "/php-files-$name";
    $pool = new PhpFilesAdapter('', 0, $directory);
    $pool->save($pool->getItem($name)->set($value)) || throw new LogicException("$name is not saved");
    $found = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($directory, FilesystemIterator::SKIP_DOTS));
    foreach ($found as $file) {
        $files[$name] = file_get_contents($file->getPathname());
    }
}
echo json_encode($files, JSON_PRETTY_PRINT | JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
