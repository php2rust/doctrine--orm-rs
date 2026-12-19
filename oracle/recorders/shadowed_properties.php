<?php

// A class and its parent that both declare a private property of the same
// name: PHP keeps a value for each. What the (array) cast, reflection, lazy
// ghosts, hydration and the unit of work's change detection do with them.
//
// Upstream: none

declare(strict_types=1);

namespace Shadow;

use Doctrine\DBAL\DriverManager;
use Doctrine\ORM\Configuration;
use Doctrine\ORM\EntityManager;
use Doctrine\ORM\Mapping as ORM;
use Doctrine\ORM\Mapping\Driver\AttributeDriver;
use Doctrine\ORM\Tools\SchemaTool;

require __DIR__ . '/../../upstream/oracle-vendor/vendor/autoload.php';

/** The parent's property is mapped, the child's is not. */
#[ORM\MappedSuperclass]
class Base
{
    #[ORM\Id]
    #[ORM\Column(type: 'integer')]
    private ?int $id = null;
    #[ORM\Column(name: 'base_secret', type: 'string', nullable: true)]
    private ?string $secret = 'base default';
    #[ORM\Column(type: 'integer')]
    private int $code;
}

#[ORM\Entity]
#[ORM\Table(name: 'child')]
class Child extends Base
{
    private ?string $secret = 'child default';
    private int $code;
    #[ORM\Column(type: 'string', nullable: true)]
    public ?string $name = null;
}

/** The child's property is mapped, the parent's is not. */
class PlainBase
{
    private ?string $secret = 'base default';
}

#[ORM\Entity]
#[ORM\Table(name: 'mapped_child')]
class MappedChild extends PlainBase
{
    #[ORM\Id]
    #[ORM\Column(type: 'integer')]
    public ?int $id = null;
    #[ORM\Column(type: 'string', nullable: true)]
    private ?string $secret = 'child default';
}

/** Both are mapped. */
#[ORM\Entity]
#[ORM\Table(name: 'both')]
class Both extends Base
{
    #[ORM\Column(name: 'child_secret', type: 'string', nullable: true)]
    private ?string $secret = 'child default';
}

class Middle extends PlainBase
{
    private ?string $secret = 'middle default';
}

class Leaf extends Middle
{
}

class PublicChild extends PlainBase
{
    public ?string $secret = 'child default';
}

class ReadonlyBase
{
    private readonly int $prop;
}

class ReadonlyChild extends ReadonlyBase
{
    private readonly int $prop;
}

/** `(array) $object`, its keys in order. */
function raw(object $object): array
{
    $values = (array) $object;
    ksort($values, SORT_STRING);

    return $values;
}

function property(string $class, string $name): \ReflectionProperty
{
    return new \ReflectionProperty(__NAMESPACE__ . '\\' . $class, $name);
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

$out = [];

// --- (array) and reflection ---

foreach (['Child', 'MappedChild', 'Middle', 'Leaf', 'PublicChild', 'ReadonlyChild'] as $class) {
    $out['new'][$class] = raw(new (__NAMESPACE__ . '\\' . $class)());
}

foreach (['Child', 'Leaf', 'PublicChild'] as $class) {
    $out['declaring'][$class] = attempt(static fn () => property($class, 'secret')->class);
}

$child = new Child();
property('Base', 'secret')->setValue($child, 'base');
$out['set_base'] = raw($child);
property('Child', 'secret')->setValue($child, 'child');
$out['set_child'] = raw($child);
$out['get'] = [
    'base' => property('Base', 'secret')->getValue($child),
    'child' => property('Child', 'secret')->getValue($child),
];
property('Base', 'code')->setValue($child, 1);
$out['typed'] = [
    'base' => property('Base', 'code')->isInitialized($child),
    'child' => property('Child', 'code')->isInitialized($child),
    'base_value' => attempt(static fn () => property('Base', 'code')->getValue($child)),
    'child_value' => attempt(static fn () => property('Child', 'code')->getValue($child)),
    'raw' => raw($child),
];
(static function () use ($child): void {
    unset($child->secret);
})->bindTo(null, Base::class)();
$out['unset_base'] = raw($child);
$out['clone'] = raw(clone $child);

$readonly = new ReadonlyChild();
property('ReadonlyBase', 'prop')->setValue($readonly, 1);
$out['readonly'] = [
    'raw' => raw($readonly),
    'child' => attempt(static fn () => property('ReadonlyChild', 'prop')->setValue($readonly, 2)),
    'base_again' => attempt(static fn () => property('ReadonlyBase', 'prop')->setValue($readonly, 3)),
    'child_again' => attempt(static fn () => property('ReadonlyChild', 'prop')->setValue($readonly, 4)),
    'raw_after' => raw($readonly),
];

// --- lazy ghosts ---

$initializer = static function (Child $child): void {
    property('Base', 'secret')->setValue($child, 'loaded base');
};
$ghost = new Child();
(new \ReflectionClass(Child::class))->resetAsLazyGhost($ghost, $initializer);
$out['ghost'] = ['lazy' => lazy($ghost), 'raw' => raw($ghost)];
property('Child', 'secret')->setRawValueWithoutLazyInitialization($ghost, 'raw child');
$out['ghost_raw_child'] = ['lazy' => lazy($ghost), 'raw' => raw($ghost)];
$out['ghost_read_child'] = [
    'value' => property('Child', 'secret')->getValue($ghost), 'lazy' => lazy($ghost),
];
$out['ghost_read_base'] = [
    'value' => property('Base', 'secret')->getValue($ghost), 'lazy' => lazy($ghost), 'raw' => raw($ghost),
];

$ghost = new Child();
(new \ReflectionClass(Child::class))->resetAsLazyGhost($ghost, $initializer);
(new \ReflectionClass(Child::class))->markLazyObjectAsInitialized($ghost);
$out['ghost_marked'] = raw($ghost);

// --- the entity manager ---

$config = new Configuration();
$config->setMetadataDriverImpl(new AttributeDriver([]));
$config->enableNativeLazyObjects(true);
$connection = DriverManager::getConnection(['driver' => 'pdo_sqlite', 'memory' => true]);
$em = new EntityManager($connection, $config);
$tool = new SchemaTool($em);
$tool->createSchema([$em->getClassMetadata(Child::class), $em->getClassMetadata(MappedChild::class)]);

$out['fields'] = [
    'Child' => $em->getClassMetadata(Child::class)->getColumnNames(),
    'MappedChild' => $em->getClassMetadata(MappedChild::class)->getColumnNames(),
    'Both' => attempt(static fn () => $em->getClassMetadata(Both::class)->getColumnNames()),
];
$rows = static fn (string $table): array => $connection->fetchAllAssociative('SELECT * FROM ' . $table);
$changes = static function (object $entity) use ($em): array {
    $em->getUnitOfWork()->computeChangeSets();

    return $em->getUnitOfWork()->getEntityChangeSet($entity);
};

$child = new Child();
property('Base', 'id')->setValue($child, 1);
property('Base', 'code')->setValue($child, 10);
property('Child', 'code')->setValue($child, 20);
property('Base', 'secret')->setValue($child, 'base');
property('Child', 'secret')->setValue($child, 'child');
$em->persist($child);
$em->flush();
$out['child_stored'] = $rows('child');
property('Child', 'secret')->setValue($child, 'child changed');
$out['child_change'] = $changes($child);
property('Base', 'secret')->setValue($child, 'base changed');
$out['base_change'] = $changes($child);
$em->flush();
$out['base_stored'] = $rows('child');
$em->clear();
$found = $em->find(Child::class, 1);
$out['child_found'] = raw($found);
$metadata = $em->getClassMetadata(Child::class);
$out['child_field'] = [
    'get' => $metadata->getFieldValue($found, 'secret'),
    'set' => attempt(static function () use ($metadata, $found): array {
        $metadata->setFieldValue($found, 'secret', 'field');

        return raw($found);
    }),
];
$em->refresh($found);
$out['child_refreshed'] = raw($found);
$em->clear();
$reference = $em->getReference(Child::class, 1);
$out['reference'] = ['lazy' => lazy($reference), 'raw' => raw($reference)];
$out['reference_read'] = [
    'child' => property('Child', 'secret')->getValue($reference),
    'base' => property('Base', 'secret')->getValue($reference),
    'lazy' => lazy($reference),
    'raw' => raw($reference),
];

$mapped = new MappedChild();
$mapped->id = 1;
property('PlainBase', 'secret')->setValue($mapped, 'base');
property('MappedChild', 'secret')->setValue($mapped, 'child');
$em->persist($mapped);
$em->flush();
$out['mapped_stored'] = $rows('mapped_child');
property('PlainBase', 'secret')->setValue($mapped, 'base changed');
$out['mapped_base_change'] = $changes($mapped);
property('MappedChild', 'secret')->setValue($mapped, 'child changed');
$out['mapped_child_change'] = $changes($mapped);
$em->flush();
$em->clear();
$out['mapped_found'] = raw($em->find(MappedChild::class, 1));

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR), "\n";
