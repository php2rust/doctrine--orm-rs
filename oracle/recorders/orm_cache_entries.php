<?php
// serialize() of the second-level cache's entries and keys, for
// tests/cache_serialization_test.rs, which builds the same objects.

declare(strict_types=1);

namespace Doctrine\Deprecations {
    final class Deprecation
    {
        public static function trigger(string $package, string $link, string $message, mixed ...$args): void
        {
        }
    }
}

namespace {

    ini_set('display_errors', 'stderr');
    error_reporting(E_ALL);

    $root = __DIR__ . '/../../upstream/doctrine';
    spl_autoload_register(static function (string $class) use ($root): void {
        foreach (['Doctrine\\ORM\\' => "$root/orm/src/", 'Doctrine\\DBAL\\' => "$root/dbal/src/"] as $prefix => $dir) {
            $file = $dir . str_replace('\\', '/', substr($class, strlen($prefix))) . '.php';
            if (str_starts_with($class, $prefix) && is_file($file)) {
                require_once $file;

                return;
            }
        }
    });


    use Doctrine\DBAL\Cache\ArrayResult;
    use Doctrine\ORM\Cache;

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
    echo json_encode(array_map(static fn ($value) => base64_encode(serialize($value)), $values), JSON_PRETTY_PRINT | JSON_THROW_ON_ERROR), "\n";
}
