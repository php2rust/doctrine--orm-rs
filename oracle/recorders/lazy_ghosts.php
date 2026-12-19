<?php

// PHP 8.4's native lazy ghosts on entities: what
// ReflectionClass::newLazyGhost(), resetAsLazyGhost() and the rest do to an
// object, and how the entity manager treats such an entity.
//
// Upstream: none

declare(strict_types=1);

namespace Lazy;

use Doctrine\DBAL\DriverManager;
use Doctrine\ORM\Configuration;
use Doctrine\ORM\EntityManager;
use Doctrine\ORM\Mapping as ORM;
use Doctrine\ORM\Mapping\Driver\AttributeDriver;
use Doctrine\ORM\Tools\SchemaTool;

require __DIR__ . '/../../upstream/oracle-vendor/vendor/autoload.php';

#[ORM\Entity]
#[ORM\Table(name: 'item')]
class Item
{
    #[ORM\Id]
    #[ORM\Column(type: 'integer')]
    public ?int $id = null;
    #[ORM\Column(type: 'string', nullable: true)]
    private ?string $name = null;
    #[ORM\Column(type: 'integer')]
    public int $count = 5;
    #[ORM\ManyToOne(targetEntity: self::class, cascade: ['persist'])]
    public ?Item $ref = null;
    public string $unmapped = 'default';

    public function getName(): ?string
    {
        return $this->name;
    }

    public function setName(?string $name): void
    {
        $this->name = $name;
    }
}

#[ORM\Entity]
#[ORM\Table(name: 'readonly_item')]
class ReadonlyItem
{
    #[ORM\Id]
    #[ORM\Column(type: 'integer')]
    public ?int $id = null;

    public function __construct(
        #[ORM\Column(type: 'integer')]
        public readonly int $prop,
    ) {
    }
}

#[ORM\Entity]
#[ORM\Table(name: 'final_readonly_item')]
final class FinalReadonlyItem
{
    #[ORM\Id]
    #[ORM\Column(type: 'integer')]
    public ?int $id = null;

    public function __construct(
        #[ORM\Column(type: 'integer')]
        public readonly int $prop,
    ) {
    }
}

/** The declared properties by their unmangled names, without initialization. */
function raw(object $object): array
{
    $values = [];
    foreach ((array) $object as $key => $value) {
        $name = ($position = strrpos((string) $key, "\0")) === false ? $key : substr($key, $position + 1);
        $values[$name] = is_object($value) ? $value::class : $value;
    }

    return $values;
}

function lazy(object $object): bool
{
    return (new \ReflectionClass($object))->isUninitializedLazyObject($object);
}

function attempt(\Closure $closure): mixed
{
    try {
        return $closure();
    } catch (\Throwable $e) {
        return ['class' => $e::class, 'message' => $e->getMessage()];
    }
}

function item(int $id, string $name): Item
{
    $item = new Item();
    $item->id = $id;
    $item->setName($name);
    $item->unmapped = 'changed';

    return $item;
}

$out = [];
$class = new \ReflectionClass(Item::class);
$calls = 0;
$initializer = static function (Item $item) use (&$calls): void {
    $calls++;
    $item->id = 9;
    $item->setName('loaded');
};
/** An item that became a lazy ghost, with no call of its initializer yet. */
$reset = static function (?\Closure $with = null) use (&$calls, $class, $initializer): Item {
    $calls = 0;
    $item = item(1, 'one');
    $class->resetAsLazyGhost($item, $with ?? $initializer);

    return $item;
};

// --- the object alone ---

$ghost = $class->newLazyGhost($initializer);
$out['new'] = ['lazy' => lazy($ghost), 'raw' => raw($ghost), 'calls' => $calls];
$out['new_read'] = [
    'name' => $ghost->getName(), 'lazy' => lazy($ghost), 'calls' => $calls, 'raw' => raw($ghost),
];

$item = $reset();
$out['reset'] = ['lazy' => lazy($item), 'raw' => raw($item), 'calls' => $calls];
$out['reset_again'] = attempt(static function () use ($class, $item, $initializer) {
    $class->resetAsLazyGhost($item, $initializer);

    return 'done';
});
$out['reset_write'] = [
    'count' => $item->count = 7, 'lazy' => lazy($item), 'calls' => $calls, 'raw' => raw($item),
];
$class->resetAsLazyGhost($item, $initializer);
$out['reset_loaded'] = ['lazy' => lazy($item), 'raw' => raw($item), 'calls' => $calls];

$item = $reset();
$isset = isset($item->ref);
$out['isset'] = ['isset' => $isset, 'lazy' => lazy($item), 'calls' => $calls];

$item = $reset();
$initialized = $class->getProperty('count')->isInitialized($item);
$out['is_initialized'] = ['initialized' => $initialized, 'lazy' => lazy($item), 'calls' => $calls];

$item = $reset();
$value = $class->getProperty('count')->getValue($item);
$out['get_value'] = ['value' => $value, 'lazy' => lazy($item), 'calls' => $calls];

$item = $reset();
$class->getProperty('name')->setValue($item, 'set');
$out['set_value'] = ['name' => $item->getName(), 'lazy' => lazy($item), 'calls' => $calls];

$item = $reset();
unset($item->count);
$out['unset'] = ['lazy' => lazy($item), 'calls' => $calls, 'raw' => raw($item)];

$item = $reset();
$class->getProperty('id')->setRawValueWithoutLazyInitialization($item, 3);
$class->getProperty('unmapped')->skipLazyInitialization($item);
$out['skipped'] = [
    'id' => $item->id, 'unmapped' => $item->unmapped, 'lazy' => lazy($item), 'calls' => $calls, 'raw' => raw($item),
];
$item->id = 4;
$out['skipped_write'] = ['lazy' => lazy($item), 'calls' => $calls, 'id' => $item->id];
$item->getName();
$out['skipped_loaded'] = ['lazy' => lazy($item), 'calls' => $calls, 'raw' => raw($item)];

$item = $reset();
foreach ($class->getProperties() as $property) {
    $property->skipLazyInitialization($item);
}
$out['all_skipped'] = ['lazy' => lazy($item), 'calls' => $calls, 'raw' => raw($item)];

$item = $reset();
$class->markLazyObjectAsInitialized($item);
$out['marked'] = ['lazy' => lazy($item), 'calls' => $calls, 'raw' => raw($item)];

$item = $reset();
$class->initializeLazyObject($item);
$class->initializeLazyObject($item);
$out['initialized'] = ['lazy' => lazy($item), 'calls' => $calls, 'raw' => raw($item)];

$item = $reset();
$clone = clone $item;
$out['cloned'] = ['lazy' => lazy($item), 'clone_lazy' => lazy($clone), 'calls' => $calls, 'raw' => raw($clone)];

$item = $reset(static function (Item $item) use (&$calls): void {
    $calls++;
    $item->count = 6;
    $item->setName('partial');
    throw new \RuntimeException('failed');
});
$out['failed'] = [
    'error' => attempt(static fn () => $item->getName()), 'lazy' => lazy($item), 'calls' => $calls, 'raw' => raw($item),
    'again' => attempt(static fn () => $item->getName()), 'calls_again' => $calls,
];

$item = $reset(static function () use (&$calls): void {
    $calls++;
    throw new \RuntimeException('failed');
});
$class->getProperty('id')->setRawValueWithoutLazyInitialization($item, 3);
attempt(static fn () => $item->getName());
$out['failed_skipped'] = ['lazy' => lazy($item), 'raw' => raw($item), 'id' => $item->id, 'calls' => $calls];

$inside = [];
$item = $reset(static function (Item $item) use (&$inside, $class): void {
    $inside = ['lazy' => lazy($item), 'name' => $item->getName(), 'count' => $item->count, 'raw' => raw($item)];
    $inside['reset'] = attempt(static function () use ($class, $item) {
        $class->resetAsLazyGhost($item, static function (): void {
        });

        return 'done';
    });
});
$item->getName();
$out['inside'] = $inside;

foreach ([ReadonlyItem::class, FinalReadonlyItem::class] as $name) {
    $readonly = new \ReflectionClass($name);
    $item = new $name(1);
    $item->id = 1;
    $calls = 0;
    $readonly->resetAsLazyGhost($item, static function (object $item) use ($readonly, &$calls): void {
        $calls++;
        $readonly->getProperty('prop')->setValue($item, 2);
    });
    $out['readonly'][$readonly->getShortName()] = [
        'lazy' => lazy($item),
        'raw' => raw($item),
        'prop' => attempt(static fn () => $item->prop),
        'calls' => $calls,
        'id' => attempt(static fn () => $item->id),
        'calls_after_id' => $calls,
        'lazy_after' => lazy($item),
        'raw_after' => raw($item),
    ];
}

// --- with an entity manager ---

/** Records the events, and whether their entity is lazy. */
class Listener
{
    public array $log = [];

    public function __call(string $name, array $arguments): void
    {
        $this->log[] = $name . ' ' . (lazy($arguments[0]->getObject()) ? 'lazy' : 'initialized');
    }

    public function take(): array
    {
        $log = $this->log;
        $this->log = [];

        return $log;
    }
}

$config = new Configuration();
$config->setMetadataDriverImpl(new AttributeDriver([]));
$config->enableNativeLazyObjects(true);
$em = new EntityManager(DriverManager::getConnection(['driver' => 'pdo_sqlite', 'memory' => true], $config), $config);
$listener = new Listener();
$em->getEventManager()->addEventListener(
    ['postLoad', 'preUpdate', 'postUpdate', 'preRemove', 'postRemove'],
    $listener,
);
$metadata = $em->getClassMetadata(Item::class);
(new SchemaTool($em))->createSchema([
    $metadata, $em->getClassMetadata(ReadonlyItem::class), $em->getClassMetadata(FinalReadonlyItem::class),
]);
$uow = $em->getUnitOfWork();
$db = $em->getConnection();
$stored = static fn (): array => $db->fetchAllAssociative('SELECT id, name, count FROM item ORDER BY id');
$rename = static fn (string $name) => $db->executeStatement('UPDATE item SET name = ? WHERE id = 1', [$name]);

/** What Foundry's PersistedObjectsTracker does, with its PersistenceManager::autorefresh(). */
function track(EntityManager $em, object $object, ?array &$inside = null): void
{
    $class = new \ReflectionClass($object);
    $id = $object->id;
    $snapshot = raw($object);
    $class->resetAsLazyGhost($object, static function (object $object) use ($em, $class, $id, $snapshot, &$inside): void {
        $inside = ['lazy' => lazy($object), 'uninitialized' => $em->isUninitializedObject($object)];
        $set = static function (string $name, mixed $value) use ($class, $object): void {
            $property = $class->getProperty($name);
            if (! $property->isReadOnly() || ! $property->isInitialized($object)) {
                $property->setValue($object, $value);
            }
        };
        try {
            $em->refresh($object);
            if ($em->getClassMetadata($object::class)->getIdentifierValues($object)) {
                return;
            }
        } catch (\Throwable) {
        }

        $em->detach($object);
        $found = $em->find($object::class, $id);
        foreach ($found ? raw($found) : $snapshot as $name => $value) {
            $set($name, $value);
        }
    });
}

/** Two saved items; the first one refers to the second when asked. */
$fresh = static function (bool $reference = false) use ($em, $db, $listener): array {
    $em->clear();
    $db->executeStatement('DELETE FROM item');
    $one = item(1, 'one');
    $two = item(2, 'two');
    if ($reference) {
        $one->ref = $two;
    }

    $em->persist($two);
    $em->persist($one);
    $em->flush();
    $listener->take();

    return [$one, $two];
};

// A managed entity that became a lazy ghost.
[$one] = $fresh();
track($em, $one, $inside);
$out['managed'] = [
    'lazy' => lazy($one),
    'uninitialized' => $em->isUninitializedObject($one),
    'contains' => $em->contains($one),
    'in_identity_map' => $uow->isInIdentityMap($one),
    'state' => $uow->getEntityState($one),
    'identifier' => $uow->getEntityIdentifier($one),
    'identifier_values' => $metadata->getIdentifierValues($one),
    'name_value' => $metadata->getFieldValue($one, 'name'),
    'lazy_after' => lazy($one),
];
$em->persist($one);
$em->flush();
$out['managed_flush'] = ['lazy' => lazy($one), 'log' => $listener->take(), 'stored' => $stored()];
$rename('foo');
$out['managed_read'] = [
    'name' => $one->getName(), 'inside' => $inside, 'lazy' => lazy($one), 'contains' => $em->contains($one),
    'raw' => raw($one), 'log' => $listener->take(),
];
$one->setName('bar');
$em->flush();
$out['managed_write'] = ['log' => $listener->take(), 'stored' => $stored()];

// A change made through the ghost.
[$one] = $fresh();
track($em, $one);
$db->executeStatement('UPDATE item SET count = 8 WHERE id = 1');
$one->setName('written');
$em->flush();
$out['written'] = ['raw' => raw($one), 'log' => $listener->take(), 'stored' => $stored()];

// find() and a query on a lazy managed entity.
[$one] = $fresh();
track($em, $one);
$rename('foo');
$found = $em->find(Item::class, 1);
$out['find'] = ['same' => $found === $one, 'lazy' => lazy($one), 'log' => $listener->take()];
$found = $em->getRepository(Item::class)->findOneBy(['name' => 'foo']);
$out['find_one_by'] = [
    'same' => $found === $one, 'lazy' => lazy($one), 'raw' => raw($one), 'log' => $listener->take(),
];

// refresh() and initializeObject() of the ghost itself.
[$one] = $fresh();
track($em, $one, $inside);
$inside = null;
$rename('foo');
$em->refresh($one);
$out['refresh'] = ['inside' => $inside, 'lazy' => lazy($one), 'raw' => raw($one), 'log' => $listener->take()];
[$one] = $fresh();
track($em, $one, $inside);
$inside = null;
$rename('foo');
$em->initializeObject($one);
$out['initialize_object'] = [
    'inside' => $inside, 'lazy' => lazy($one), 'raw' => raw($one), 'log' => $listener->take(),
];

// A detached entity.
[$one] = $fresh();
track($em, $one);
$rename('foo');
$em->clear();
$out['detached'] = [
    'lazy' => lazy($one), 'name' => $one->getName(), 'raw' => raw($one), 'contains' => $em->contains($one),
    'found' => raw($em->find(Item::class, 1)), 'log' => $listener->take(),
];

// A deleted entity.
foreach (['managed', 'cleared'] as $case) {
    [$one] = $fresh();
    track($em, $one);
    $db->executeStatement('DELETE FROM item WHERE id = 1');
    if ($case === 'cleared') {
        $em->clear();
    }

    $out['deleted'][$case] = [
        'name' => $one->getName(), 'raw' => raw($one), 'lazy' => lazy($one), 'contains' => $em->contains($one),
    ];
}

$listener->take();

// remove() of a ghost.
[$one] = $fresh();
track($em, $one);
$em->remove($one);
$out['removed'] = ['lazy' => lazy($one), 'contains' => $em->contains($one)];
$em->flush();
$out['removed_flush'] = ['lazy' => lazy($one), 'log' => $listener->take(), 'stored' => $stored()];

// A new entity that is a ghost: flush() runs its own initializer.
$fresh();
$new = $class->newLazyGhost(static function (Item $item): void {
    $item->setName('three');
});
$class->getProperty('id')->setRawValueWithoutLazyInitialization($new, 3);
$em->persist($new);
$out['persisted'] = ['lazy' => lazy($new), 'stored' => $stored()];
$em->flush();
$out['persisted_flush'] = ['lazy' => lazy($new), 'stored' => $stored()];

// Another entity that refers to the ghost.
[$one, $two] = $fresh(true);
track($em, $two);
$one->setName('changed');
$em->flush();
$out['referenced'] = ['lazy' => lazy($two), 'log' => $listener->take(), 'stored' => $stored()];

// A readonly property.
foreach ([ReadonlyItem::class, FinalReadonlyItem::class] as $name) {
    $item = new $name(1);
    $item->id = 1;
    $em->persist($item);
    $em->flush();
    track($em, $item);
    $out['readonly_entity'][(new \ReflectionClass($name))->getShortName()] = [
        'lazy' => lazy($item), 'prop' => attempt(static fn () => $item->prop), 'id' => $item->id,
        'lazy_after' => lazy($item), 'contains' => $em->contains($item),
    ];
}

$listener->take();

// --- getReference() ---

$fresh(true);
$em->clear();
$reference = $em->getReference(Item::class, 1);
$out['reference'] = [
    'lazy' => lazy($reference), 'raw' => raw($reference), 'id' => $reference->id, 'lazy_after' => lazy($reference),
    'same' => $em->getReference(Item::class, 1) === $reference,
];
$out['reference_read'] = [
    'name' => $reference->getName(), 'lazy' => lazy($reference), 'raw' => raw($reference), 'log' => $listener->take(),
    'ref' => raw($reference->ref), 'ref_lazy' => lazy($reference->ref),
];
// resetAsLazyGhost() of a loaded reference, and of one that is still lazy.
track($em, $reference);
$rename('again');
$out['reference_reset'] = ['lazy' => lazy($reference), 'name' => $reference->getName(), 'log' => $listener->take()];
$out['reference_lazy_reset'] = attempt(static function () use ($class, $reference, $initializer) {
    $class->resetAsLazyGhost($reference->ref, $initializer);

    return 'done';
});

$em->clear();
$missing = $em->getReference(Item::class, 42);
$out['missing'] = [
    'error' => attempt(static fn () => $missing->getName()),
    'initialize' => attempt(static fn () => $em->initializeObject($missing)),
    'lazy' => lazy($missing),
    'raw' => raw($missing),
    'contains' => $em->contains($missing),
];

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR), "\n";
