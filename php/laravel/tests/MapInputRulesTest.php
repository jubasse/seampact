<?php

declare(strict_types=1);

namespace Seampact\Laravel\Tests;

use Illuminate\Translation\ArrayLoader;
use Illuminate\Translation\Translator;
use Illuminate\Validation\Factory;
use PHPUnit\Framework\TestCase;
use Seampact\Codegen\Runtime\Nullability;
use Seampact\Codegen\Runtime\Presence;
use Seampact\Laravel\Runtime\ContractIssue;
use Seampact\Laravel\Runtime\InputTree;
use Seampact\Laravel\Runtime\Position;
use Seampact\Laravel\Runtime\TypeRule;

/**
 * The `<map>.*` rules of a generated FormRequest run in Laravel's validator: every key a JSON object can hold is a value
 * that is checked, whatever Laravel's key paths make of it, and its issue names the key itself.
 */
final class MapInputRulesTest extends TestCase
{
    private const ODD_KEYS = [
        '', ' ', '.', '*', 'a.b', 'a*', '0', '5', '00', '-1', 'x/y', 'a~b', '~1', '~3', '{first}', '{last}', '\\', 'a\\',
        '\\.', '\\*', 'é', "a\nb", '__dot__', '|', ':', ',', 'm', 'body',
    ];

    public function testAWrongValueIsRefusedUnderAnyKeyAtEveryDepth(): void
    {
        $grid = new \stdClass();
        foreach (self::ODD_KEYS as $outer) {
            $inner = new \stdClass();
            foreach (self::ODD_KEYS as $key) {
                $inner->{$key} = (object) ['name' => 5];
            }
            $grid->{$outer} = $inner;
        }

        $expected = [];
        foreach (self::ODD_KEYS as $outer) {
            foreach (self::ODD_KEYS as $key) {
                $expected[] = '/grid/' . self::pointerSegment($outer) . '/' . self::pointerSegment($key) . '/name';
            }
        }

        self::assertEqualsCanonicalizing($expected, self::refused((object) ['grid' => $grid], 'body.grid.*.*.name'));
    }

    public function testAMemberNameEndingInABackslashIsNoEscapeOfTheNextDot(): void
    {
        $body = (object) ['a\\' => (object) ['k' => 5]];

        self::assertSame(['/a\\/k'], self::refused($body, 'body.' . InputTree::escape('a\\') . '.*'));
    }

    private static function pointerSegment(string $key): string
    {
        return str_replace(['~', '/'], ['~0', '~1'], $key);
    }

    /** @return list<string> the pointers of the strings `$ruleKey` refuses in `$body` */
    private static function refused(\stdClass $body, string $ruleKey): array
    {
        $input = InputTree::withBody([], [], [], $body);
        $rule = new TypeRule($input, Position::Member, TypeRule::STRING, Presence::Required, Nullability::NotNull);
        (new Factory(new Translator(new ArrayLoader(), 'en')))->make($input->validationData(), [$ruleKey => ['bail', $rule]])->passes();

        return array_map(static fn (ContractIssue $issue): string => $issue->pointer, $input->issues());
    }
}
