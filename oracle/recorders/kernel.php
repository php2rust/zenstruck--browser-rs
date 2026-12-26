<?php
// Upstream's test kernel (lib/test_kernel.php), on the oracle's Composer
// install.
//
// Records:
// - "versions": vendor/composer/installed.php's versions (package name to
//   normalized version, null for a package only provided or replaced)
//   and "dev": the packages only the root's require-dev reaches;
// - "platform": what FrameworkExtension asks of PHP: the loaded
//   extensions and the OPENSSL_CIPHER_* constants;
// - "functions": the names of PHP's own functions;
// - "requests": [method, URL, parameters, status, URL after the redirects,
//   content] of requests to the kernel;
// - "classes": every class PHP declared afterwards (lib/declared_classes.php).
//
// Paths are written from ROOT: the vendor directory is ROOT/vendor and
// upstream's package ROOT/project.
//
// Output: crates/browser/tests/data/kernel.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/declared_classes.php';
require __DIR__.'/lib/test_kernel.php';

use Composer\InstalledVersions;
use Symfony\Component\BrowserKit\Exception\LogicException;
use Zenstruck\Browser\Tests\Fixture\Kernel;

$root = static fn (string $s): string => str_replace(
    ['/oracle/vendor', PROJECT],
    ['ROOT/vendor', 'ROOT/project'],
    $s,
);

$kernel = new Kernel('test', true);
$kernel->boot();
$client = $kernel->getContainer()->get('test.client');
$requests = [];
$request = static function (string $method, string $url, array $parameters = []) use ($client, &$requests): void {
    try {
        $client->request($method, $url, $parameters);
    } catch (LogicException) {
    }
    $response = $client->getInternalResponse();
    $requests[] = [$method, $url, $parameters, $response->getStatusCode(), $client->getHistory()->current()->getUri(), 500 > $response->getStatusCode() ? $response->getContent() : ''];
};
foreach (['/page1', '/page2', '/page1?start-session=1', '/read-session', '/text', '/xml', '/javascript', '/redirect1', '/exception', '/invalid-page', '/user', '/login'] as $url) {
    $request('GET', $url);
}
$request('POST', '/login', ['_username' => 'kevin', '_password' => 'invalid']);
$request('POST', '/login', ['_username' => 'kevin', '_password' => 'pass', '_remember_me' => 'on']);
$request('GET', '/user');
$client->getCookieJar()->expire('MOCKSESSID');
$client->enableProfiler();
$request('GET', '/user');
$client->getProfile()->getCollectors();
$request('GET', '/logout');
$request('GET', '/user');
$client->loginUser(new Symfony\Component\Security\Core\User\InMemoryUser('kevin', 'pass'));
$request('GET', '/user');
$container = $kernel->getContainer()->get('test.service_container');
$container->get('security.token_storage')->getToken();
$container->get('session.factory')->createSession()->start();
$kernel->shutdown();

$versions = [];
$dev = [];
foreach (InstalledVersions::getAllRawData() as $data) {
    foreach ($data['versions'] as $packageName => $package) {
        $versions[$packageName] = $package['version'] ?? null;
        if ($package['dev_requirement'] ?? false) {
            $dev[] = $packageName;
        }
    }
}
ksort($versions);
sort($dev);

$ciphers = [];
foreach (get_defined_constants() as $constant => $value) {
    if (str_starts_with($constant, 'OPENSSL_CIPHER_')) {
        $ciphers[$constant] = $value;
    }
}
$platform = ['extensions' => get_loaded_extensions(), 'openssl_ciphers' => $ciphers];

$json = static fn (mixed $value): string => json_encode($value, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR);
foreach (['versions' => $versions, 'dev' => $dev, 'platform' => $platform, 'functions' => get_defined_functions()['internal'], 'requests' => $requests] as $key => $value) {
    echo 'versions' === $key ? '{' : '', $json($key), ': ', $json($value), ",\n";
}
echo '"classes": [', "\n", implode(",\n", array_map($json, declared_classes($root))), "\n]}\n";
