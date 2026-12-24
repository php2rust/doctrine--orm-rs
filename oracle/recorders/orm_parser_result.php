<?php
// serialize() of Doctrine\ORM\Query\ParserResult with each finalizer and
// executor, for tests/parser_result_serialization_test.rs, which builds
// the same results, and upstream's result serialized by ORM 2.17.0. The
// executors whose constructors walk a DQL tree are
// made without their constructors.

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
    use Doctrine\ORM\Query\Exec;
    use Doctrine\ORM\Query\ParserResult;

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

    /** An executor without its constructor, with these private or protected properties. */
    function executor(string $class, array $properties): Exec\AbstractSqlExecutor
    {
        $executor = (new ReflectionClass($class))->newInstanceWithoutConstructor();
        foreach ($properties as $name => $value) {
            (new ReflectionProperty($class, $name))->setValue($executor, $value);
        }

        return $executor;
    }

    $temp = ['createTempTableSql' => 'CREATE', 'dropTempTableSql' => 'DROP', 'insertSql' => 'INSERT'];

    $results = [];

    $results['empty'] = new ParserResult();

    $result = new ParserResult();
    $result->setSqlFinalizer(new Exec\SingleSelectSqlFinalizer('SELECT é'));
    $rsm = $result->getResultSetMapping();
    $rsm->addEntityResult('App\\User', 'u', 'user');
    $rsm->markPartialEntityResult('u');
    $rsm->addFieldResult('u', 'id_0', 'id', 'App\\Person');
    $rsm->addJoinedEntityResult('App\\Address', 'a', 'u', 'address');
    $rsm->addMetaResult('u', 'address_id_1', 'address_id', true, 'integer');
    $rsm->setDiscriminatorColumn('u', 'discr_2');
    $rsm->addIndexBy('u', 'id');
    $rsm->addScalarResult('sclr_3', 1, 'integer');
    $rsm->addScalarResult('sclr_4', 'total');
    $rsm->addScalarResult('5', '7');
    $rsm->addEnumResult('sclr_4', 'App\\Suit');
    $rsm->addMetadataParameterMapping('p', 'discriminatorValue');
    $result->addParameterMapping('name', 0);
    $result->addParameterMapping('name', 2);
    $result->addParameterMapping(1, 1);
    $results['single select'] = $result;

    foreach (
        [
            'finalized select' => new Exec\FinalizedSelectExecutor('SELECT 1'),
            'single table' => executor(Exec\SingleTableDeleteUpdateExecutor::class, ['sqlStatements' => 'DELETE']),
            'multi table delete' => executor(Exec\MultiTableDeleteExecutor::class, ['sqlStatements' => ['D1', 'D2']] + $temp),
            'multi table update' => executor(
                Exec\MultiTableUpdateExecutor::class,
                ['sqlStatements' => ['U1', 'U2'], 'sqlParameters' => [['a', '1'], []], 'numParametersInUpdateClause' => 2] + $temp,
            ),
        ] as $name => $executor
    ) {
        $result = new ParserResult();
        $result->setSqlFinalizer(new Exec\PreparedExecutorFinalizer($executor));
        $results[$name] = $result;
    }

    $result = new ParserResult();
    $result->setSqlExecutor(executor(Exec\SingleSelectExecutor::class, ['sqlStatements' => 'SELECT 1']));
    $results['legacy executor'] = $result;

    $out = [];
    foreach ($results as $name => $result) {
        $serialized = serialize($result);
        if (serialize(unserialize($serialized)) !== $serialized) {
            throw new LogicException($name);
        }

        $out[$name] = base64_encode($serialized);
    }

    $out['2.17.0'] = base64_encode(rtrim(file_get_contents(
        "$root/orm/tests/Tests/ORM/Functional/ParserResults/single_select_2_17_0.txt",
    ), "\n"));

    echo json_encode($out, JSON_PRETTY_PRINT | JSON_THROW_ON_ERROR), "\n";
}
