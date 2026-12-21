<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\TestCase;
use Seampact\Codegen\Runtime\ApiContract;
use Seampact\Codegen\Runtime\BoundaryState;
use Seampact\Codegen\Runtime\ContractRefusal;
use Seampact\Codegen\Runtime\InputDecoding;
use Seampact\Codegen\Tests\Support\ScriptedHooks;
use Seampact\Hooks\RequestView;
use Symfony\Component\HttpFoundation\Request;

/** Step 1 on the include request role: the requested relationship names, and the 400s of the cases the role pins. */
final class IncludeDecodingTest extends TestCase
{
    public function testTheNamesAreReadInRequestOrderWithDuplicatesRemoved(): void
    {
        $state = self::state('getNote');

        $decoded = InputDecoding::read(self::request('include=tags,mainTag,tags'), $state);

        self::assertSame(['tags', 'mainTag'], $decoded->query['include']);
        self::assertSame(['tags', 'mainTag'], $state->query['include']);
    }

    public function testAnEmptyValueIsTheEmptySet(): void
    {
        self::assertSame([], InputDecoding::read(self::request('include='), self::state('listNotes'))->query['include']);
    }

    public function testNoKeyRequestsNothing(): void
    {
        self::assertArrayNotHasKey('include', InputDecoding::read(self::request(''), self::state('getNote'))->query);
    }

    public function testTheKeySentTwiceIsRefused(): void
    {
        self::assertSame([['in' => 'query', 'pointer' => '/include', 'rule' => 'type']], self::issues('getNote', 'include=tags&include=mainTag'));
    }

    /** @return iterable<string, array{string, list<array{in: string, pointer: string, rule: string}>}> */
    public static function refusedValues(): iterable
    {
        yield 'an unknown name' => ['include=author', [['in' => 'query', 'pointer' => '/include/0', 'rule' => 'pattern']]];
        yield 'a dotted path' => ['include=tags.notes', [['in' => 'query', 'pointer' => '/include/0', 'rule' => 'pattern']]];
        yield 'an empty item' => ['include=tags,,mainTag', [['in' => 'query', 'pointer' => '/include/1', 'rule' => 'pattern']]];
        yield 'a trailing comma' => ['include=tags,', [['in' => 'query', 'pointer' => '/include/1', 'rule' => 'pattern']]];
        yield 'an encoded comma' => ['include=tags%2CmainTag', [['in' => 'query', 'pointer' => '/include/0', 'rule' => 'pattern']]];
    }

    /** @param list<array{in: string, pointer: string, rule: string}> $expected */
    #[DataProvider('refusedValues')]
    public function testAValueThatNamesNoRelationshipIsRefused(string $query, array $expected): void
    {
        self::assertSame($expected, self::issues('getNote', $query));
    }

    public function testTheKeyOnAnOperationOfTheFormatWithoutTheParameterIsRefused(): void
    {
        self::assertSame([['in' => 'query', 'pointer' => '/include', 'rule' => 'unknownKeys']], self::issues('createNote', 'include=tags'));
    }

    public function testTheKeyUnderAFormatWithoutTheRoleIsAnOrdinaryQueryKey(): void
    {
        self::assertSame('tags', InputDecoding::read(self::request('include=tags'), self::state('health'))->query['include']);
    }

    /** @return list<mixed> */
    private static function issues(string $operationId, string $query): array
    {
        try {
            InputDecoding::read(self::request($query), self::state($operationId));
        } catch (ContractRefusal $refusal) {
            self::assertSame('api.schema_invalid', $refusal->contractCode);

            return is_array($refusal->params?->issues) ? array_values($refusal->params->issues) : [];
        }

        self::fail('The request was decoded.');
    }

    private static function state(string $operationId): BoundaryState
    {
        return new BoundaryState(ApiContract::of(NotesRelationshipsContract::class), $operationId, ['noteId' => 'n1'], new RequestView('GET', '/v1/notes', []), ScriptedHooks::none());
    }

    private static function request(string $query): Request
    {
        return Request::create('/v1/notes' . ($query === '' ? '' : "?{$query}"));
    }
}
