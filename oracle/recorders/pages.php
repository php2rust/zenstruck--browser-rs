<?php
// Random steps of the browser on upstream's pages and on random pages.
//
// Records "scenarios": [page or null, [[method, arguments, null or [class,
// message]], ...], [URL, answer or null]]. "page" is the HTML that the test
// kernel gives for /page1 (null: upstream's page). "answer" is what the pages /submit-form and /http-method
// tell about the request.
//
// The environment variables CASES and SEED change the scenarios.
//
// Output: crates/browser/tests/data/pages.json

ini_set('display_errors', 'stderr');
ini_set('memory_limit', '-1');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/test_kernel.php';

use Zenstruck\Browser\HtmlBrowser;
use Zenstruck\Browser\Tests\Fixture\Kernel;

$cases = (int) (getenv('CASES') ?: 400);
mt_srand((int) (getenv('SEED') ?: 1));

const PAGE = PROJECT.'/tests/Fixture/files/page1.html';
const WORDS = ['a', 'b', 'Go', 'Save it', 'x y', 'one', 'two', '1', '0', "it's", 'a "b"', 'é', 'link', ' go ', ''];

function pick(array $values): mixed
{
    return $values[mt_rand(0, count($values) - 1)];
}

function maybe(string $text, int $chance = 2): string
{
    return 0 === mt_rand(0, $chance - 1) ? $text : '';
}

function attribute(string $name, string $value): string
{
    return ' '.$name.'="'.htmlspecialchars($value).'"';
}

function word(): string
{
    return htmlspecialchars(pick(WORDS));
}

/** The attributes that a locator can find. */
function names(array $names): string
{
    return maybe(attribute('id', pick(['a', 'b', 'one', 'i-1', 'x y'])))
        .maybe(attribute('name', pick($names)), 4 === count($names) ? 5 : 2)
        .maybe(attribute('title', pick(WORDS)), 4)
        .maybe(attribute('class', pick(['c', 'c d', 'one'])), 4);
}

function field(): string
{
    $names = names(['a', 'b', 'f', 'n[]', 'n[x]', 'n[y][]', 'one', '']);
    $state = maybe(' disabled', 8).maybe(attribute('placeholder', pick(WORDS)), 5);
    $value = maybe(attribute('value', pick(WORDS)));
    $option = static fn (): string => '<option'.maybe(attribute('value', pick(WORDS))).maybe(' selected', 4).maybe(' disabled', 8).'>'.word().'</option>';
    $field = match (mt_rand(0, 9)) {
        0, 1 => '<input'.maybe(attribute('type', pick(['text', 'email', 'hidden', 'password', 'number', 'TEXT', 'other', 'reset', 'button']))).$names.$state.$value.'>',
        2, 3 => '<input type="checkbox"'.$names.$state.$value.maybe(' checked').'>',
        4, 5 => '<input type="radio"'.$names.$state.$value.maybe(' checked').'><input type="radio"'.names(['a', 'b', 'f']).$value.'>',
        6 => '<input type="file"'.names(['f', 'g', 'h[]', 'h[]']).$state.maybe(' multiple').'>',
        7 => '<textarea'.$names.$state.'>'.word().'</textarea>',
        default => '<select'.$names.$state.maybe(' multiple').'>'.$option().$option().maybe('<optgroup label="g">'.$option().'</optgroup>').'</select>',
    };

    return match (mt_rand(0, 3)) {
        0 => $field,
        1 => '<label>'.word().' '.$field.'</label>',
        default => '<label'.attribute('for', pick(['a', 'b', 'one', 'i-1'])).'>'.maybe('<b>x</b> ', 5).word().'</label>'.$field,
    };
}

function button(): string
{
    $names = names(['a', 's', 's', 'n[]']);

    return match (mt_rand(0, 4)) {
        0 => '<input type="'.pick(['submit', 'image', 'SUBMIT']).'"'.$names.maybe(attribute('value', pick(WORDS))).maybe(attribute('alt', pick(WORDS)), 4).'>',
        default => '<button'.maybe(' type="'.pick(['submit', 'button', 'reset', 'submit']).'"').$names.maybe(attribute('value', pick(WORDS))).maybe(' disabled', 10).maybe(' form="form"', 8).'>'.word().maybe('<i>x</i>', 6).'</button>',
    };
}

function anchor(): string
{
    return '<a'.maybe(attribute('href', pick(['/page2', '/text', '#x', '', '?q=1', 'page2', '/invalid', '/redirect1', 'http://localhost/page2?a[]=b c', 'mailto:a@b.c'])), 1).names(['a', 'b', 'c', 'd', 'e']).'>'.word().maybe('<img'.attribute('alt', pick(WORDS)).'>', 5).'</a>';
}

function form(): string
{
    $form = '<form'.maybe(attribute('action', pick(['/submit-form', '/submit-form', '/http-method', '/http-method?x=1&a=2', ''])), 1).maybe(attribute('method', pick(['post', 'POST', 'get', 'put', '']))).maybe(' enctype="multipart/form-data"').maybe(' id="form"', 3).'>';
    for ($i = mt_rand(1, 6); $i > 0; --$i) {
        $form .= field()."\n";
    }
    for ($i = mt_rand(0, 3); $i > 0; --$i) {
        $form .= button()."\n";
    }

    return (0 === mt_rand(0, 9) ? '<fieldset disabled>'.$form.'</form></fieldset>' : $form.'</form>')."\n";
}

function page(): string
{
    $body = '';
    for ($i = mt_rand(1, 5); $i > 0; --$i) {
        $body .= match (mt_rand(0, 6)) {
            0 => anchor(),
            1 => '<h1'.names(['a', 'b', 'c', 'd', 'e']).'>'.word().'  <b>'.word().'</b></h1>',
            2 => '<ul><li class="c">'.word().'</li><li>'.word().'</li></ul>',
            3 => pick([button(), field(), '<script>one</script>', '<p style="display:none">two</p>', '<!-- one -->']),
            default => form(),
        }."\n";
    }

    return "<!DOCTYPE html>\n<html lang=\"en\"><head><title>".word()."</title></head><body>\n".$body.'</body></html>';
}

function locator(bool $own): string
{
    return $own
        ? pick(['Input 1', 'input2', 'input_3', 'Input 4', 'input_4', 'Input 6', 'input_6[]', 'Input 7', 'input_7[]', 'Radio 1', 'Radio 2', 'radio3', 'input_8', 'Input 5', 'Input 9', 'Submit', 'Submit B', 'Submit D', 'Submit Exception', 'Submit Redirect', 'a link', 'exception link', '#link a', 'h1', 'li', 'Username', 'Password', 'Remember me', 'Log in', 'input 1', 'missing', 'Input'])
        : pick(['a', 'b', 'f', 'g', 'h[]', 'n[]', 'n[x]', 'n[y][]', 'one', 'i-1', 'x y', 'Go', 'Save it', "it's", 'a "b"', 'é', '#a', '#b', '.c', 'button', 'form button', 'a:first-child', 'h1', 'li', '1', '0', '', 'input', 'select', 'link', '[name="a"]']);
}

function css(bool $own): string
{
    return $own
        ? pick(['h1', 'li', 'ul li', 'p#link', 'p > a', 'title', 'html', 'meta[name="description"]', 'input[type="radio"]', 'option', 'form', 'button', 'missing', 'url loc', 'a:contains("link")', '>', 'Input 1', 'input1'])
        : pick(['h1', 'li', 'a', 'b', '.c', '#a', '[name="a"]', 'input', 'option', 'form', 'button', 'title', 'html', 'missing', 'script', 'p', '']);
}

/** The names and the values of elements of the page that fit the method. */
function targets(?string $page): Closure
{
    static $document = [];
    $html = $page ?? file_get_contents(PAGE);
    if (($document[0] ?? null) !== $html) {
        $document = [$html, new DOMDocument()];
        @$document[1]->loadHTML('<?xml encoding="utf-8"?>'.$html);
    }
    $xpath = new DOMXPath($document[1]);

    return static function (string $method, string $default) use ($xpath): string {
        if (0 === mt_rand(0, 4)) {
            return $default;
        }
        $query = match ($method) {
            'click', 'clickAndIntercept' => '//button|//a|//input[@type="submit" or @type="image"]',
            'checkField', 'uncheckField', 'assertChecked', 'assertNotChecked' => '//input[@type="checkbox" or @type="radio"]',
            'attachFile' => '//input[@type="file"]',
            'selectField', 'selectFieldOption', 'selectFieldOptions', 'assertSelected', 'assertNotSelected' => '//select|//select|//input[@type="radio" or @type="checkbox"]',
            'value' => '//option|//input[@type="radio" or @type="checkbox"]',
            default => '//input|//textarea|//select',
        };
        $found = [];
        foreach ($xpath->query($query) as $element) {
            foreach ('value' === $method ? ['value'] : ['id', 'name', 'title'] as $name) {
                if ($element->hasAttribute($name)) {
                    $found[] = $element->getAttribute($name);
                }
            }
            if (in_array($element->nodeName, ['option', 'button', 'a'], true)) {
                $found[] = $element->textContent;
            }
        }

        return $found ? pick($found) : $default;
    };
}

function step(bool $own, Closure $target): array
{
    $word = static fn (): string => $own ? pick(['h1 title', 'title', 'option 1', 'option 2', 'option 3', 'input 1', 'Kevin', 'list', '', 'text content', 'success', 'ONE']) : pick(WORDS);
    $url = static fn (): string => pick(['/page1', '/page2', '/submit-form', '/text', '/login', 'http://localhost/page1', '/page1?foo=bar']);
    $method = pick([
        'click', 'click', 'click', 'clickAndIntercept', 'fillField', 'fillField', 'checkField', 'checkField', 'uncheckField', 'selectField', 'selectField', 'selectFieldOption',
        'selectFieldOption', 'selectFieldOptions', 'selectFieldOptions', 'attachFile', 'assertSee', 'assertNotSee', 'assertSeeIn', 'assertNotSeeIn', 'assertSeeElement',
        'assertNotSeeElement', 'assertElementCount', 'assertElementAttributeContains', 'assertElementAttributeNotContains', 'assertFieldEquals', 'assertFieldNotEquals',
        'assertSelected', 'assertNotSelected', 'assertChecked', 'assertNotChecked', 'assertContains', 'assertNotContains', 'assertOn', 'assertNotOn', 'assertStatus',
        'assertSuccessful', 'assertHeaderEquals', 'assertHeaderContains', 'assertContentType', 'assertHtml', 'assertRedirected', 'visit',
    ]);

    return [$method, match ($method) {
        'click', 'clickAndIntercept', 'checkField', 'uncheckField', 'assertChecked', 'assertNotChecked' => [$target($method, locator($own))],
        'fillField', 'selectFieldOption', 'assertFieldEquals', 'assertFieldNotEquals', 'assertSelected', 'assertNotSelected' => [$target($method, locator($own)), $target('value', $word())],
        'selectField' => [$target($method, locator($own)), pick([null, $target('value', $word()), [$target('value', $word()), $target('value', $word())], []])],
        'selectFieldOptions' => [$target($method, locator($own)), pick([[$target('value', $word()), $target('value', $word())], [$target('value', $word())], []])],
        'attachFile' => [$target($method, locator($own)), pick([['attachment.txt'], ['attachment.txt', 'xml.xml'], ['missing.txt']])],
        'assertSee', 'assertNotSee', 'assertContains', 'assertNotContains' => [$word()],
        'assertSeeIn', 'assertNotSeeIn' => [css($own), $word()],
        'assertSeeElement', 'assertNotSeeElement' => [css($own)],
        'assertElementCount' => [css($own), mt_rand(0, 3)],
        'assertElementAttributeContains', 'assertElementAttributeNotContains' => [css($own), pick(['id', 'name', 'content', 'lang', 'class', 'href', 'value']), $word()],
        'assertOn', 'assertNotOn', 'visit' => [$url()],
        'assertStatus' => [pick([200, 200, 302, 404, 500])],
        'assertHeaderEquals' => [pick(['content-type', 'X-Missing']), pick([null, 'text/html; charset=UTF-8', 'text/plain; charset=UTF-8', 'x'])],
        'assertHeaderContains' => [pick(['content-type', 'X-Missing']), pick(['text', 'json', 'charset'])],
        'assertContentType' => [pick(['html', 'json', 'xml', 'text/plain'])],
        default => [],
    }];
}

$own = file_get_contents(PAGE);
$kernel = new Kernel('test', true);
$kernel->boot();
$client = $kernel->getContainer()->get('test.client');
$client->disableReboot();

$scenarios = [];
for ($i = 0; $i < $cases; ++$i) {
    $page = 0 === mt_rand(0, 2) ? null : page();
    file_put_contents(PAGE, $page ?? $own);
    $isOwn = null === $page;
    $target = targets($page);
    $steps = [['visit', [$isOwn ? pick(['/page1', '/page1', '/page1', '/login', '/xml', '/text', '/exception', '/redirect1', '/missing']) : '/page1']]];
    for ($j = mt_rand(1, 7); $j > 0; --$j) {
        $steps[] = step($isOwn, $target);
    }
    $steps[] = ['click', [pick($isOwn ? ['Submit', 'Submit C', 'Log in'] : ['s', 'form button', 'Go', '[type="submit"]'])]];
    $client->getCookieJar()->clear();
    $browser = (new HtmlBrowser($client))->followRedirects();
    $done = [];
    foreach ($steps as [$method, $arguments]) {
        $actual = 'attachFile' === $method
            ? [$arguments[0], count($arguments[1]) > 1 ? array_map(static fn (string $name) => PROJECT.'/tests/Fixture/files/'.$name, $arguments[1]) : PROJECT.'/tests/Fixture/files/'.$arguments[1][0]]
            : $arguments;
        $failure = null;
        try {
            $browser->{$method}(...$actual);
        } catch (Throwable $e) {
            $failure = [$e::class, str_replace(PROJECT.'/tests/Fixture/files/', 'FILES/', $e->getMessage())];
        }
        $done[] = [$method, $arguments, $failure];
    }
    $url = $client->getHistory()->current()->getUri();
    $answer = json_decode((string) $client->getInternalResponse()->getContent(), true);
    if (is_array($answer) && str_contains($url, '/http-method')) {
        $answer = array_intersect_key($answer, ['method' => 1, 'query' => 1, 'request' => 1, 'files' => 1]);
    }
    $scenarios[] = [$page, $done, [$url, is_array($answer) ? $answer : null]];
}

echo json_encode(['scenarios' => $scenarios], JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION);
