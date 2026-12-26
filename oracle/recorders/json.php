<?php
// The JSON assertions: random and upstream documents, expressions, schemas
// and expectations through Zenstruck\Browser\Json.
//
// Records:
// - "search": [document, [[expression, result or ["throws", class,
//   message]], ...]]: the compliance cases of mtdowling/jmespath.php and
//   random expressions;
// - "json_path": the same with usingJsonPath();
// - "schema": [document, schema, null or [class, message]]: the cases of
//   justinrainbow/json-schema's tests and random schemas;
// - "assertions": [document, method, arguments, null or [class, message]].
//
// The environment variables CASES (random cases of each kind) and SEED
// change the random part.
//
// Output: crates/browser/tests/data/json.json

ini_set('display_errors', 'stderr');
ini_set('memory_limit', '-1');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/typed.php';

use Zenstruck\Browser\Json;

$cases = (int) (getenv('CASES') ?: 300);
mt_srand((int) (getenv('SEED') ?: 1));

function pick(array $values): mixed
{
    return $values[mt_rand(0, count($values) - 1)];
}

function failure(callable $f): ?array
{
    try {
        $f();
    } catch (Throwable $e) {
        return [$e::class, $e->getMessage()];
    }

    return null;
}

const KEYS = ['foo', 'bar', 'baz', 'a', 'b-c', 'd e', '@x:y', '0', '10', 'Foo', "\u{e9}", ''];
const WORDS = ['foo', 'bar', 'foobar', '', '0', '1', '10', '1.0', ' 1', 'a b', "\u{e9}t\u{e9}", 'null', 'BAR', "it's", 'x"y', '{foo}', '1e1', "\u{1f600}"];

function scalar(): mixed
{
    return match (mt_rand(0, 9)) {
        0 => null,
        1 => true,
        2 => false,
        3, 4 => mt_rand(-3, 12),
        5 => pick([0.5, 1.0, -2.25, 10.0, 1e25, 1.1, 0.1]),
        default => pick(WORDS),
    };
}

function document(int $depth): mixed
{
    $kind = $depth > 0 ? mt_rand(0, 9) : 9;
    if ($kind < 4) {
        $object = new stdClass();
        for ($i = mt_rand(0, 4); $i > 0; --$i) {
            $object->{pick(KEYS)} = document($depth - 1);
        }

        return $object;
    }
    if ($kind < 8) {
        $list = [];
        $scalars = mt_rand(0, 2);
        for ($i = mt_rand(0, 4); $i > 0; --$i) {
            $list[] = match ($scalars) {
                0 => mt_rand(-3, 12),
                1 => pick(WORDS),
                default => document($depth - 1),
            };
        }

        return $list;
    }

    return scalar();
}

function json(mixed $value): string
{
    return json_encode($value, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION);
}

// JMESPath

function identifier(): string
{
    return pick(['foo', 'bar', 'baz', 'a', 'foo', 'bar', '"b-c"', '"d e"', '"@x:y"', '"0"', '"\u00e9"', '""', 'Foo', 'missing']);
}

const JMES_FUNCTIONS = ['abs' => 1, 'avg' => 1, 'ceil' => 1, 'contains' => 2, 'ends_with' => 2, 'floor' => 1, 'join' => 2, 'keys' => 1, 'length' => 1, 'map' => -1, 'max' => 1, 'max_by' => -2, 'merge' => 2, 'min' => 1, 'min_by' => -2, 'not_null' => 3, 'reverse' => 1, 'sort' => 1, 'sort_by' => -2, 'starts_with' => 2, 'sum' => 1, 'to_array' => 1, 'to_number' => 1, 'to_string' => 1, 'type' => 1, 'values' => 1, 'unknown' => 1];

/** The text without a character, or with another one. */
function broken(string $text): string
{
    $position = mt_rand(0, mb_strlen($text));

    return mb_substr($text, 0, $position)
        .pick(['.', '[', ']', '&', '(', '"', '`', "'", ' ', '=', '#', '-', '|'])
        .mb_substr($text, $position + mt_rand(0, 1));
}

function jmespath(int $depth): string
{
    if ($depth <= 0) {
        return pick([identifier(), identifier(), '@', '*', '[*]', '[]', '['.mt_rand(-3, 3).']', '`'.str_replace('`', '\\`', json(scalar())).'`', "'".str_replace("'", "\\'", pick(WORDS))."'"]);
    }
    $next = static fn (): string => jmespath($depth - 1);

    return match (mt_rand(0, 17)) {
        0, 1, 2 => $next().'.'.pick([identifier(), '*', identifier()]),
        3 => $next().'['.mt_rand(-3, 3).']',
        4 => $next().'['.pick(['', mt_rand(-3, 3)]).':'.pick(['', mt_rand(-3, 3)]).pick(['', ':', ':'.mt_rand(-2, 2)]).']',
        5 => $next().'[*]',
        6 => $next().'[]',
        7 => $next().'[?'.jmespath($depth - 2).pick([' == ', ' != ', ' < ', ' <= ', ' > ', ' >= ', ' && ', ' || ']).jmespath($depth - 2).']',
        8 => $next().' | '.$next(),
        9 => $next().pick([' || ', ' && ']).$next(),
        10 => $next().pick([' == ', ' != ', ' < ', ' <= ', ' > ', ' >= ']).$next(),
        11 => '!'.$next(),
        12 => '('.$next().')',
        13 => $next().'.['.jmespath($depth - 2).', '.jmespath($depth - 2).']',
        14 => $next().'.{'.identifier().': '.jmespath($depth - 2).', x: '.jmespath($depth - 2).'}',
        15, 16 => jmespath_call($depth - 1),
        // broken text
17 => broken($next()),
    };
}

function jmespath_call(int $depth): string
{
    $name = array_rand(JMES_FUNCTIONS);
    $count = JMES_FUNCTIONS[$name];
    $expression = static fn (): string => '&'.jmespath($depth - 1);
    $arguments = match ($count) {
        -1 => [$expression(), jmespath($depth)],
        -2 => [jmespath($depth), $expression()],
        default => array_map(static fn () => jmespath($depth), range(1, $count)),
    };
    if (0 === mt_rand(0, 15)) {
        array_pop($arguments);
    }

    return $name.'('.implode(', ', $arguments).')';
}

function search(string $document, array $expressions, bool $jsonPath): array
{
    $json = new Json($document);
    $json = $jsonPath ? $json->usingJsonPath() : $json;

    return [$document, array_map(static fn (string $e) => [$e, typed_call(static fn () => $json->search($e))], $expressions)];
}

$search = [];
foreach (glob('/work/upstream/mtdowling/jmespath.php/tests/compliance/*.json') as $file) {
    foreach (json_decode(file_get_contents($file)) as $suite) {
        $search[] = search(json($suite->given), array_values(array_unique(array_column($suite->cases, 'expression'))), false);
    }
}
for ($i = 0; $i < $cases; ++$i) {
    $search[] = search(json(document(3)), array_map(static fn () => jmespath(mt_rand(1, 4)), range(1, 4)), false);
}

// JSONPath

function json_path(): string
{
    $path = '$';
    for ($i = mt_rand(0, 4); $i > 0; --$i) {
        $path .= pick([
            '.foo', '.bar', '.a', '.*', '..foo', '..*', '[*]', '[0]', '[-1]', "['b-c']", "['@x:y']", '["foo"]',
            '[1:3]', '[::2]', '[::-1]', "['foo','bar']", '[0,1]', '[?@.foo]', '[?@.foo == 1]', '[?@ > 2]',
            "[?@.a == 'foo']", '[?length(@) > 1]', '[?count(@.*) == 1]', '[?!@.foo]', '[?@ != null]', '.missing', '[', '.',
        ]);
    }

    return $path;
}

$jsonPath = [];
for ($i = 0; $i < $cases; ++$i) {
    $jsonPath[] = search(json(document(3)), array_map(json_path(...), range(1, 4)), true);
}

// JSON schema

const TYPES = ['string', 'integer', 'number', 'boolean', 'null', 'array', 'object', 'any', 'other'];

function schema(int $depth): stdClass
{
    $schema = new stdClass();
    for ($i = mt_rand(0, 3); $i > 0; --$i) {
        $keyword = pick([
            'type', 'type', 'type', 'properties', 'properties', 'items', 'items', 'required', 'required3', 'enum', 'minimum', 'maximum',
            'exclusiveMinimum', 'exclusiveMaximum', 'multipleOf', 'divisibleBy', 'minLength', 'maxLength', 'pattern', 'format', 'minItems',
            'maxItems', 'uniqueItems', 'additionalItems', 'additionalProperties', 'patternProperties', 'minProperties', 'maxProperties',
            'dependencies', 'not', 'allOf', 'anyOf', 'oneOf', 'extends', 'disallow', 'const', 'title', 'default',
        ]);
        $next = static fn (): stdClass => schema($depth - 1);
        $flat = $depth <= 0;
        $value = match ($keyword) {
            'type' => 0 === mt_rand(0, 3) ? ($flat || mt_rand(0, 1) ? [pick(TYPES), pick(TYPES)] : [pick(TYPES), $next()]) : pick(TYPES),
            'properties', 'patternProperties' => (static function () use ($flat, $next, $keyword) {
                $properties = new stdClass();
                for ($i = mt_rand(0, 2); !$flat && $i > 0; --$i) {
                    $properties->{'properties' === $keyword ? pick(KEYS) : pick(['^f', 'a', '[0-9]+', '^$', '.', '/'])} = $next();
                }

                return $properties;
            })(),
            'items' => $flat ? new stdClass() : (mt_rand(0, 2) ? $next() : [$next(), $next()]),
            'required' => [pick(KEYS), pick(KEYS)],
            'required3' => (bool) mt_rand(0, 1),
            'enum' => [scalar(), scalar(), document(1)],
            'const' => document(1),
            'minimum', 'maximum' => pick([0, 1, 5, 2.5, -1]),
            'exclusiveMinimum', 'exclusiveMaximum', 'uniqueItems' => (bool) mt_rand(0, 2),
            'multipleOf', 'divisibleBy' => pick([2, 0.5, 3, 0.1, 1]),
            'minLength', 'maxLength', 'minItems', 'maxItems', 'minProperties', 'maxProperties' => mt_rand(0, 4),
            'pattern' => pick(['^f', 'o+$', '^\d+$', '/', "\u{e9}", '^.{2,3}$']),
            'format' => pick(['date', 'date-time', 'time', 'utc-millisec', 'regex', 'color', 'style', 'phone', 'uri', 'uri-reference', 'email', 'ip-address', 'ipv4', 'ipv6', 'host-name', 'hostname', 'other']),
            'additionalItems', 'additionalProperties' => $flat || mt_rand(0, 1) ? (bool) mt_rand(0, 1) : $next(),
            'dependencies' => (object) [pick(KEYS) => pick([pick(KEYS), [pick(KEYS), pick(KEYS)], $flat ? new stdClass() : $next()])],
            'not', 'extends' => $flat ? new stdClass() : $next(),
            'allOf', 'anyOf', 'oneOf' => $flat ? [new stdClass()] : [$next(), $next()],
            'disallow' => pick([pick(TYPES), [pick(TYPES), pick(TYPES)]]),
            'title' => 'A title',
            'default' => scalar(),
        };
        $schema->{'required3' === $keyword ? 'required' : $keyword} = $value;
    }

    return $schema;
}

/** A schema with definitions and references to them. */
function referring_schema(): stdClass
{
    $schema = schema(2);
    $schema->definitions = (object) ['one' => schema(1), 'a/b~c' => schema(1), 'loop' => (object) ['items' => (object) ['$ref' => '#/definitions/loop'], 'type' => pick(TYPES)]];
    $schema->properties = (object) [pick(KEYS) => (object) ['$ref' => pick(['#/definitions/one', '#/definitions/a~1b~0c', '#/definitions/loop', '#/definitions/missing', '#', '#/properties'])]];

    return $schema;
}

$formats = [
    'date' => ['2020-02-29', '2021-02-29', '2020-1-1', ''], 'date-time' => ['2020-01-01T00:00:00Z', '2020-01-01T25:00:00Z', '2020-01-01T00:00:00.12+02:00', '2020-01-01 00:00:00Z', '2016-12-31T23:59:60Z', '2000-05-01T12:12:12'],
    'time' => ['12:00:00', '24:00:00', '1:00:00', '12:00'], 'utc-millisec' => ['1', 1, 1.5, -1, 'x'], 'regex' => ['^a', '(', '\d', '/'],
    'color' => ['red', '#fff', '#ffffff', '#ff', 'RED', 'orange', 'blurple'], 'style' => ['color: red', 'color: #fff; margin: 0', 'x', 'a:b;;c:d'], 'phone' => ['+1 (555) 123-4567', '555', '5551234567', '123 456 7890'],
    'uri' => ['http://example.com', '/a', '//a/b', 'x', 'urn:a:b', 'http://a b'], 'uri-reference' => ['/a', '//a/b', 'a b', '', '#x', 'http://a/', '\\\\WINDOWS'], 'email' => ['a@b.c', 'a@b', "\u{e9}@b.c", '@', 'a b@c.d', 'joe.bloggs@example.com'],
    'ipv4' => ['1.2.3.4', '256.1.1.1', '1.2.3', '::1'], 'ip-address' => ['1.2.3.4', '01.2.3.4'], 'ipv6' => ['::1', '1.2.3.4', '::g', 'fe80::1%eth0', '::ffff:1.2.3.4'],
    'host-name' => ['example.com', 'a_b', '-a', str_repeat('a', 64), 'a..b', 'a.'], 'hostname' => ['localhost', '1', 'x-', ''], 'other' => ['x'],
];

$schemas = [];
foreach ($formats as $format => $values) {
    foreach ($values as $value) {
        $schemas[] = [json($value), json(['format' => $format])];
    }
}
// Some of these classes are for a PHPUnit whose setUp() has no return type.
spl_autoload_register(static function (string $class): void {
    if (str_starts_with($class, 'JsonSchema\\Tests\\')) {
        $file = '/work/upstream/justinrainbow/json-schema/tests/'.strtr(substr($class, 17), '\\', '/').'.php';
        eval(preg_replace(['~^<\?php~', '~(function setUp\(\))(?!\s*:)~'], ['', '$1: void'], file_get_contents($file)));
    }
});
foreach (glob('/work/upstream/justinrainbow/json-schema/tests/Constraints/*Test.php') as $file) {
    if (!str_contains(file_get_contents($file), 'function getInvalidTests')) {
        continue;
    }
    $class = new ReflectionClass('JsonSchema\\Tests\\Constraints\\'.basename($file, '.php'));
    $test = $class->newInstanceArgs($class->getConstructor()->getNumberOfRequiredParameters() ? ['test'] : []);
    foreach (['getInvalidTests', 'getValidTests'] as $provider) {
        $method = new ReflectionMethod($test, $provider);
        foreach ($method->invoke($test) as $case) {
            [$document, $schema] = array_values($case);
            if (is_string($document) && is_string($schema) && strlen($document.$schema) < 20000) {
                $schemas[] = [$document, $schema];
            }
        }
    }
}
for ($i = 0; $i < $cases; ++$i) {
    $schema = json(mt_rand(0, 4) ? schema(3) : referring_schema());
    for ($j = 0; $j < 4; ++$j) {
        $schemas[] = [json(document(3)), $schema];
    }
}
$schemas = array_map(static function (array $case) {
    [$document, $schema] = $case;

    return [$document, $schema, failure(static fn () => (new Json($document))->assertMatchesSchema($schema))];
}, $schemas);

// Expectations

const EXPECTATIONS = ['isEmpty', 'isNotEmpty', 'isNull', 'isNotNull', 'hasCount', 'doesNotHaveCount', 'contains', 'doesNotContain', 'equals', 'isNotEqualTo', 'is', 'isNot', 'isTrue', 'isFalse', 'isTruthy', 'isFalsy', 'isGreaterThan', 'isGreaterThanOrEqualTo', 'isLessThan', 'isLessThanOrEqualTo', 'isSubsetOf', 'hasSubset', 'isNotSubsetOf', 'notHasSubset', 'assertHas', 'assertMissing', 'assertMatches', 'assertThat', 'assertThatEach'];

$assertions = [];
for ($i = 0; $i < 10 * $cases; ++$i) {
    $document = json(mt_rand(0, 2) ? document(2) : scalar());
    $method = pick(EXPECTATIONS);
    $value = static fn () => json_decode(mt_rand(0, 3) ? json(mt_rand(0, 1) ? document(2) : scalar()) : $document, true);
    $arguments = match ($method) {
        'isEmpty', 'isNotEmpty', 'isNull', 'isNotNull', 'isTrue', 'isFalse', 'isTruthy', 'isFalsy' => [],
        'hasCount', 'doesNotHaveCount' => [mt_rand(0, 4)],
        'assertHas', 'assertMissing', 'assertThat', 'assertThatEach' => [pick(['foo', 'bar', 'foo.bar', '[0].foo', 'foo[0].bar', 'a', '"b-c"', 'foo.', '@', "x'y", '[*]', '*'])],
        'assertMatches' => [pick(['foo', 'foo.bar', '[0]', 'length(@)', '@']), $value()],
        default => [$value()],
    };
    $callback = static fn (Json $json) => $json->isNotEmpty();
    $assertions[] = [$document, $method, array_map(typed_value(...), $arguments), failure(static fn () => (new Json($document))->{$method}(...$arguments, ...(str_starts_with($method, 'assertThat') ? [$callback] : [])))];
}

echo json_encode(['search' => $search, 'json_path' => $jsonPath, 'schema' => $schemas, 'assertions' => $assertions], JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_INVALID_UTF8_SUBSTITUTE);
