<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use PHPUnit\Framework\TestCase;
use Seampact\Codegen\Runtime\ApiContract;
use Seampact\Codegen\Runtime\BoundaryState;
use Seampact\Codegen\Runtime\PageReply;
use Seampact\Codegen\Runtime\Replies;
use Seampact\Codegen\Runtime\ResourceIris;
use Seampact\Hooks\RequestView;
use Symfony\Component\HttpFoundation\Request;

/** The record slots a JSON:API body reads: `$collection`, `$id`, `$fields`, and `$itemId` and `$itemFields` per page element. */
final class JsonApiRecordSlotsTest extends TestCase
{
    public function testAPageWritesEachElementWithItsTypeIdAttributesAndSelfLink(): void
    {
        $state = self::stateOf('listTasks', ['page[number]' => 1, 'page[size]' => 2]);

        [$body] = PageReply::render($state, 'page%5Bnumber%5D=1&page%5Bsize%5D=2', '/v1/tasks', [(object) ['taskId' => 't1', 'title' => 'a'], (object) ['taskId' => 't2', 'title' => 'b']], ['total' => 3], 200);

        self::assertInstanceOf(\stdClass::class, $body);
        self::assertEquals([
            (object) ['type' => 'tasks', 'id' => 't1', 'attributes' => (object) ['title' => 'a'], 'links' => (object) ['self' => '/v1/tasks/t1']],
            (object) ['type' => 'tasks', 'id' => 't2', 'attributes' => (object) ['title' => 'b'], 'links' => (object) ['self' => '/v1/tasks/t2']],
        ], $body->data);
    }

    public function testThePageLinksKeepTheBracketedParameterNamesPercentEncoded(): void
    {
        $state = self::stateOf('listTasks', ['page[number]' => 2, 'page[size]' => 1]);

        [$body] = PageReply::render($state, 'page%5Bnumber%5D=2&page%5Bsize%5D=1', '/v1/tasks', [(object) ['taskId' => 't2', 'title' => 'b']], ['total' => 3], 200);

        self::assertInstanceOf(\stdClass::class, $body);
        self::assertInstanceOf(\stdClass::class, $body->links);
        self::assertSame('?page%5Bsize%5D=1&page%5Bnumber%5D=3', $body->links->next);
        self::assertSame('?page%5Bsize%5D=1&page%5Bnumber%5D=1', $body->links->prev);
        self::assertSame('?page%5Bsize%5D=1&page%5Bnumber%5D=3', $body->links->last);
    }

    public function testAnItemElementWithoutAnIdWritesNoIdAndNoAttributes(): void
    {
        $state = self::stateOf('listTasks', []);

        [$body] = PageReply::render($state, '', '/v1/tasks', [(object) ['title' => 'a']], ['total' => 1], 200);

        self::assertInstanceOf(\stdClass::class, $body);
        self::assertEquals([(object) ['type' => 'tasks', 'attributes' => (object) ['title' => 'a']]], $body->data);
    }

    public function testAnItemBodyWritesTheRecordWithoutItsIdMemberAsAttributes(): void
    {
        $state = self::stateOf('getTask', [], ['taskId' => 't1']);
        $payload = (object) ['taskId' => 't1', 'title' => 'a', 'done' => false];

        $slots = ResourceIris::successSlots(Request::create('/v1/tasks/t1'), $state, [], 'item', $payload);
        $body = Replies::successBody($state->contract->format('getTask'), 'item', $payload, 200, '/v1/tasks/t1', $slots);

        self::assertSame('tasks', $slots['collection']);
        self::assertSame('t1', $slots['id']);
        self::assertEquals((object) ['data' => (object) ['type' => 'tasks', 'id' => 't1', 'attributes' => (object) ['title' => 'a', 'done' => false], 'links' => (object) ['self' => '/v1/tasks/t1']]], $body);
    }

    public function testAnArrayRecordIsSplitTheSameWay(): void
    {
        $state = self::stateOf('getTask', [], ['taskId' => 't1']);

        $slots = ResourceIris::successSlots(Request::create('/v1/tasks/t1'), $state, [], 'item', ['taskId' => 't1', 'title' => 'a']);

        self::assertSame('t1', $slots['id']);
        self::assertSame(['title' => 'a'], $slots['fields']);
    }

    public function testARouteOfNoResourceWritesNoRecordSlot(): void
    {
        $state = self::stateOf('getHealth', []);

        $slots = ResourceIris::successSlots(Request::create('/v1/health'), $state, [], 'item', (object) ['status' => 'up']);

        self::assertArrayNotHasKey('collection', $slots);
        self::assertArrayNotHasKey('id', $slots);
        self::assertArrayNotHasKey('fields', $slots);
    }

    /**
     * @param array<string, mixed> $query
     * @param array<string, string> $rawParameters
     */
    private static function stateOf(string $operationId, array $query, array $rawParameters = []): BoundaryState
    {
        $state = new BoundaryState(ApiContract::of(JsonApiContract::class), $operationId, $rawParameters, new RequestView('GET', '/v1/tasks', []), PageReplyTest::lookup());
        $state->query = $query;

        return $state;
    }
}
