<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use PHPUnit\Framework\TestCase;
use Seampact\Codegen\Runtime\ApiContract;
use Seampact\Codegen\Runtime\BoundaryFailure;
use Seampact\Codegen\Runtime\BoundaryState;
use Seampact\Codegen\Runtime\InputDecoding;
use Seampact\Codegen\Runtime\Replies;
use Seampact\Codegen\Tests\Support\ScriptedHooks;
use Seampact\Hooks\Field;
use Seampact\Hooks\RequestView;
use Symfony\Component\HttpFoundation\Request;

/**
 * A JSON:API item and page with relationships, from the request's include parameter to the body: the relationship
 * slots, the identifiers, the included records and the failure of a requested relationship the handler left out.
 */
final class RelationshipSlotsTest extends TestCase
{
    public function testAnItemWritesTheRequestedRelationshipsInNameOrderAndTheirRecordsOnce(): void
    {
        $note = new RelationshipsNote('n1', 'a', [self::tag('t2', 'red'), self::tag('t1', 'blue')], Field::of(self::tag('t1', 'blue')));

        $body = self::item('include=tags,mainTag', $note);

        self::assertEquals((object) [
            'data' => (object) [
                'type' => 'notes',
                'id' => 'n1',
                'attributes' => (object) ['title' => 'a'],
                'relationships' => (object) [
                    'mainTag' => (object) ['data' => self::identifier('t1', 'blue')],
                    'tags' => (object) ['data' => [self::identifier('t2', 'red'), self::identifier('t1', 'blue')]],
                ],
            ],
            'included' => [self::includedTag('t1', 'blue'), self::includedTag('t2', 'red')],
        ], $body);
    }

    public function testWithoutTheParameterTheRelationshipFieldsLeaveTheRecordAndNothingIsIncluded(): void
    {
        $body = self::item('', new RelationshipsNote('n1', 'a', [self::tag('t1', 'blue')]));

        self::assertEquals((object) ['data' => (object) ['type' => 'notes', 'id' => 'n1', 'attributes' => (object) ['title' => 'a']]], $body);
    }

    public function testAnEmptyParameterWritesNoRelationshipsAndAnEmptyIncludedList(): void
    {
        $body = self::item('include=', new RelationshipsNote('n1', 'a', [self::tag('t1', 'blue')]));

        self::assertEquals((object) ['data' => (object) ['type' => 'notes', 'id' => 'n1', 'attributes' => (object) ['title' => 'a']], 'included' => []], $body);
    }

    public function testAFilledRelationshipThatIsNotRequestedIsNotWritten(): void
    {
        $body = self::item('include=mainTag', new RelationshipsNote('n1', 'a', [self::tag('t2', 'red')], Field::of(self::tag('t1', 'blue'))));

        self::assertInstanceOf(\stdClass::class, $body);
        self::assertEquals((object) ['mainTag' => (object) ['data' => self::identifier('t1', 'blue')]], self::data($body)->relationships);
        self::assertEquals([self::includedTag('t1', 'blue')], $body->included);
    }

    public function testAnAppResourceGivesAnEmptyToOneAsNullAndAnEmptyToManyAsAnEmptyList(): void
    {
        $body = self::item('include=mainTag,tags', new RelationshipsNoteResource(['noteId' => 'n1', 'title' => 'a', 'tags' => [], 'mainTag' => null]));

        self::assertInstanceOf(\stdClass::class, $body);
        self::assertEquals((object) ['mainTag' => (object) ['data' => null], 'tags' => (object) ['data' => []]], self::data($body)->relationships);
        self::assertSame([], $body->included);
    }

    public function testARecordIsIncludedOnceWhateverTheTypeOfItsIdAndTheTargetsOwnRelationshipFieldsLeaveIt(): void
    {
        $tagWithNotes = (object) ['tagId' => 1, 'label' => 'blue', 'notes' => [(object) ['noteId' => 'n9', 'title' => 'z']]];
        $body = self::item('include=mainTag,tags', new RelationshipsNoteResource(['noteId' => 'n1', 'title' => 'a', 'tags' => [(object) ['tagId' => '1', 'label' => 'blue']], 'mainTag' => $tagWithNotes]));

        self::assertInstanceOf(\stdClass::class, $body);
        self::assertEquals([(object) ['type' => 'tags', 'id' => '1', 'attributes' => (object) ['label' => 'blue'], 'links' => (object) ['self' => '/v1/tags/1']]], $body->included);
        self::assertEquals((object) ['mainTag' => (object) ['data' => (object) ['type' => 'tags', 'id' => '1', 'meta' => (object) ['label' => 'blue'], 'self' => '/v1/tags/1']], 'tags' => (object) ['data' => [self::identifier('1', 'blue')]]], self::data($body)->relationships);
    }

    public function testAPageWritesEachElementsRelationshipsAndLeavesTheRecordsOfThePrimaryDataOutOfIncluded(): void
    {
        $first = new RelationshipsNote('n1', 'a', [self::tag('t1', 'blue')], parent: Field::ofNull());
        $second = new RelationshipsNote('n2', 'b', [self::tag('t1', 'blue'), self::tag('t2', 'red')], parent: Field::of(new RelationshipsNote('n1', 'a')));

        $body = self::page('include=parent,tags', [$first, $second]);

        self::assertEquals([
            (object) ['type' => 'notes', 'id' => 'n1', 'attributes' => (object) ['title' => 'a'], 'relationships' => (object) [
                'parent' => (object) ['data' => null],
                'tags' => (object) ['data' => [self::identifier('t1', 'blue')]],
            ], 'links' => (object) ['self' => '/v1/notes/n1']],
            (object) ['type' => 'notes', 'id' => 'n2', 'attributes' => (object) ['title' => 'b'], 'relationships' => (object) [
                'parent' => (object) ['data' => (object) ['type' => 'notes', 'id' => 'n1', 'meta' => (object) ['title' => 'a'], 'self' => '/v1/notes/n1']],
                'tags' => (object) ['data' => [self::identifier('t1', 'blue'), self::identifier('t2', 'red')]],
            ], 'links' => (object) ['self' => '/v1/notes/n2']],
        ], $body->data);
        self::assertEquals([self::includedTag('t1', 'blue'), self::includedTag('t2', 'red')], $body->included);
    }

    public function testAPageWithoutTheParameterWritesNoRelationshipAndNoIncludedMember(): void
    {
        $body = self::page('', [new RelationshipsNote('n1', 'a', [self::tag('t1', 'blue')])]);

        self::assertEquals([(object) ['type' => 'notes', 'id' => 'n1', 'attributes' => (object) ['title' => 'a'], 'links' => (object) ['self' => '/v1/notes/n1']]], $body->data);
        self::assertObjectNotHasProperty('included', $body);
    }

    public function testARequestedRelationshipTheHandlerLeftOutIsABoundaryFailureNamingTheOperationAndTheRelationship(): void
    {
        $this->expectException(BoundaryFailure::class);

        try {
            self::item('include=tags', new RelationshipsNote('n1', 'a', mainTag: Field::ofNull()));
        } catch (BoundaryFailure $failure) {
            self::assertSame("the handler left out the requested relationship 'tags'", $failure->reason);
            self::assertStringContainsString("operation 'getNote' left out the relationship 'tags'", $failure->getPrevious()?->getMessage() ?? '');

            throw $failure;
        }
    }

    public function testAPageElementThatLeavesOutARequestedRelationshipIsABoundaryFailure(): void
    {
        $this->expectException(BoundaryFailure::class);
        $this->expectExceptionMessage('a boundary step failed');

        self::page('include=mainTag', [new RelationshipsNote('n1', 'a', mainTag: Field::ofNull()), new RelationshipsNote('n2', 'b')]);
    }

    private static function item(string $query, object $note): mixed
    {
        return self::replied('getNote', '/v1/notes/n1', $query, new NoteReply($note));
    }

    /** @param list<object> $notes */
    private static function page(string $query, array $notes): \stdClass
    {
        $body = self::replied('listNotes', '/v1/notes', $query, new NotePageReply((object) ['items' => $notes, 'total' => count($notes)]));
        self::assertInstanceOf(\stdClass::class, $body);

        return $body;
    }

    private static function replied(string $operationId, string $path, string $query, object $result): mixed
    {
        $contract = ApiContract::of(NotesRelationshipsContract::class);
        $request = Request::create($path . ($query === '' ? '' : "?{$query}"));
        $state = new BoundaryState($contract, $operationId, ['noteId' => 'n1'], new RequestView('GET', $path, []), ScriptedHooks::none());
        $request->attributes->set(BoundaryState::attributeName($contract->api), $state);
        InputDecoding::read($request, $state);

        return json_decode((string) Replies::result($request, $contract->api, $result)->getContent(), false, 512, JSON_THROW_ON_ERROR);
    }

    private static function data(\stdClass $body): \stdClass
    {
        self::assertInstanceOf(\stdClass::class, $body->data);

        return $body->data;
    }

    private static function tag(string $tagId, string $label): RelationshipsTag
    {
        return new RelationshipsTag($tagId, $label);
    }

    private static function identifier(string $tagId, string $label): \stdClass
    {
        return (object) ['type' => 'tags', 'id' => $tagId, 'meta' => (object) ['label' => $label], 'self' => "/v1/tags/{$tagId}"];
    }

    private static function includedTag(string $tagId, string $label): \stdClass
    {
        return (object) ['type' => 'tags', 'id' => $tagId, 'attributes' => (object) ['label' => $label], 'links' => (object) ['self' => "/v1/tags/{$tagId}"]];
    }
}
