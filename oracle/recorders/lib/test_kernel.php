<?php
// Declares upstream's test kernel (tests/Fixture/Kernel.php) without the
// Playwright bundle, as a copy below PROJECT.

const UPSTREAM = '/work/upstream/zenstruck/browser';
const PROJECT = '/tmp/browser-kernel';

// The kernel is a copy, below a directory where it can write its cache.
mkdir(PROJECT.'/tests/Fixture/files', recursive: true);
file_put_contents(PROJECT.'/composer.json', '{}');
foreach (glob(UPSTREAM.'/tests/Fixture/files/*') as $file) {
    copy($file, PROJECT.'/tests/Fixture/files/'.basename($file));
}
copy(UPSTREAM.'/tests/Fixture/CustomException.php', PROJECT.'/tests/Fixture/CustomException.php');
$source = file_get_contents(UPSTREAM.'/tests/Fixture/Kernel.php');
foreach ([
    '~^        yield new PlaywrightSymfonyBundle\(\);\n~m',
    '~^        \$c->loadFromExtension\(.playwright.,.*?\]\]\);\n~ms',
    '~^        \$c->register\((InjectTurbo|NavigationController)::class\).*?\n~m',
    '~^        \$routes->add\(.nav.*?\n~m',
] as $pattern) {
    $source = preg_replace($pattern, '', $source, -1, $count);
    $count || throw new RuntimeException("$pattern does not match");
}
file_put_contents(PROJECT.'/tests/Fixture/Kernel.php', $source);
require PROJECT.'/tests/Fixture/CustomException.php';
require PROJECT.'/tests/Fixture/Kernel.php';
