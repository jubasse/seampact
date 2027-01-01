<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\TestCase;
use Psr\Log\LoggerInterface;
use Psr\Log\NullLogger;
use Seampact\Codegen\Runtime\ApiContract;
use Seampact\Codegen\Runtime\BoundaryState;
use Seampact\Codegen\Runtime\Decider;
use Seampact\Codegen\Runtime\Denial;
use Seampact\Codegen\Runtime\FieldRights;
use Seampact\Codegen\Runtime\HookLookup;
use Seampact\Codegen\Runtime\UnexpectedErrorListener;
use Seampact\Codegen\Runtime\WireCodec;
use Seampact\Hooks\AuthenticateHook;
use Seampact\Hooks\Decision;
use Seampact\Hooks\Purpose;
use Seampact\Hooks\RequestView;
use Seampact\Hooks\RequirementRequest;

/**
 * Restricted output members: each use site of a right is decided with its own params and pointer, and a doubt on the
 * caller or on the subject hides the member without asking.
 */
final class OutputFieldRightsTest extends TestCase
{
    public function testTwoMembersOfOneRightWithOtherParamsAreDecidedApart(): void
    {
        self::assertEquals((object) ['taskId' => 't1', 'title' => 'Write'], self::visibleTask('getTask', self::editorDecider()));
    }

    public function testTwoMembersOfOneRightWithEqualParamsAreDecidedByPointer(): void
    {
        self::assertEquals((object) ['taskId' => 't1', 'title' => 'Write'], self::visibleTask('listTasks', self::titleDecider()));
    }

    /** @return array<string, array{string}> */
    public static function restrictedRights(): array
    {
        return ['a resource' => ['onOwner'], 'no subject' => ['withoutSubject']];
    }

    #[DataProvider('restrictedRights')]
    public function testACallerWithoutAPrincipalNeverGetsItAndTheRightIsNotAsked(string $operationId): void
    {
        $askedIds = new \ArrayObject();

        $visible = self::visibleEffort($operationId, self::task(), null, self::recordingDecider($askedIds));

        self::assertEquals((object) ['id' => 'a', 'ownerId' => 'me'], $visible);
        self::assertSame([], $askedIds->getArrayCopy());
    }

    public function testAGuestEnabledRightIsAskedForACallerWithoutAPrincipal(): void
    {
        $askedIds = new \ArrayObject();
        $decider = self::recordingDecider($askedIds, static fn (mixed $id): bool => $id === 'me');

        self::assertEquals((object) self::task(), self::visibleEffort('forGuests', self::task(), null, $decider));
        self::assertEquals((object) ['id' => 'a', 'ownerId' => 'other'], self::visibleEffort('forGuests', ['ownerId' => 'other'] + self::task(), null, $decider));
        self::assertSame(['me', 'other'], $askedIds->getArrayCopy());
    }

    /** @return array<string, array{array<string, mixed>}> the members of a holder that name no subject */
    public static function holdersWithoutSubjectId(): array
    {
        return [
            'absent' => [[]],
            'null' => [['ownerId' => null]],
            'a boolean' => [['ownerId' => true]],
            'an array' => [['ownerId' => ['me']]],
            'an object' => [['ownerId' => (object) ['value' => 'me']]],
        ];
    }

    /** @param array<string, mixed> $owner */
    #[DataProvider('holdersWithoutSubjectId')]
    public function testAHolderWithoutASubjectIdLosesItAndTheRightIsNotAsked(array $owner): void
    {
        $askedIds = new \ArrayObject();
        $decider = self::recordingDecider($askedIds);
        $holder = ['id' => 'a', 'effort' => 3] + $owner;
        $visible = (object) (['id' => 'a'] + $owner);

        self::assertEquals($visible, self::visibleEffort('forGuests', $holder, new \stdClass(), $decider));
        self::assertEquals($visible, self::visibleEffort('forGuests', $holder, null, $decider));
        self::assertSame([], $askedIds->getArrayCopy());
    }

    public function testASubjectIdThatAFirstRightHidesTakesTheFieldsItDecidesWithIt(): void
    {
        $askedIds = new \ArrayObject();
        $decider = self::recordingDecider($askedIds, static fn (mixed $id): bool => $id !== 'other');

        $visible = self::visibleEffort('ownerThenEffort', ['ownerId' => 'other'] + self::task(), new \stdClass(), $decider);

        self::assertEquals((object) ['id' => 'a'], $visible);
        self::assertSame(['other'], $askedIds->getArrayCopy());
    }

    public function testARightWithoutSubjectIsAskedForAKnownCaller(): void
    {
        $askedIds = new \ArrayObject();

        $visible = self::visibleEffort('withoutSubject', self::task(), new \stdClass(), self::recordingDecider($askedIds));

        self::assertEquals((object) self::task(), $visible);
        self::assertSame([null], $askedIds->getArrayCopy());
    }

    public function testARightOnAScopeIsAskedForAKnownCallerWhateverTheHolderHas(): void
    {
        $askedIds = new \ArrayObject();
        $holder = ['id' => 'a', 'effort' => 3];

        $visible = self::visibleEffort('onScope', $holder, new \stdClass(), self::recordingDecider($askedIds));

        self::assertEquals((object) $holder, $visible);
        self::assertCount(1, $askedIds);
    }

    public function testAMemberWhoseNameAPointerEscapesIsAskedOnceAndRemoved(): void
    {
        $askedIds = new \ArrayObject();
        $decider = self::recordingDecider($askedIds, static fn (mixed $id): bool => false);
        $holder = ['id' => 'a', 'x/y' => 1, 'a~b' => 2, 'notes' => [(object) ['id' => 'n1', 'x/y' => 3], (object) ['id' => 'n2', 'x/y' => 4]]];

        $visible = self::visibleEffort('oddNames', $holder, new \stdClass(), $decider);

        self::assertEquals((object) ['id' => 'a', 'notes' => [(object) ['id' => 'n1'], (object) ['id' => 'n2']]], $visible);
        self::assertSame([null, null, null], $askedIds->getArrayCopy());
    }

    public function testEachValueOfAMapAndOfAMapOfListsIsAskedWithItsOwnId(): void
    {
        $askedIds = new \ArrayObject();
        $decider = self::recordingDecider($askedIds, static fn (mixed $id): bool => in_array($id, ['seen', 'listed'], true), 'parts.see');

        $visible = self::visibleBoard(new \stdClass(), $decider);

        self::assertSame(
            '{"byName":{"first":{"partId":"seen","x/y":1},"second":{"partId":"hidden"}},"lists":{"l":[{"partId":"listed","x/y":3},{"partId":"unlisted"}]}}',
            $visible,
        );
        self::assertSame(['seen', 'hidden', 'listed', 'unlisted'], $askedIds->getArrayCopy());
    }

    public function testAGuestGetsNoRestrictedMemberBelowAMap(): void
    {
        $askedIds = new \ArrayObject();

        $visible = self::visibleBoard(null, self::recordingDecider($askedIds, null, 'parts.see'));

        self::assertSame(
            '{"byName":{"first":{"partId":"seen"},"second":{"partId":"hidden"}},"lists":{"l":[{"partId":"listed"},{"partId":"unlisted"}]}}',
            $visible,
        );
        self::assertCount(0, $askedIds);
    }

    // The reply as the boundary writes it: encoded by the schemas, then stripped of what the caller may not see.
    private static function visibleBoard(?object $principal, Decider $decider): string
    {
        $contract = ApiContract::of(MapsContract::class);
        $state = new BoundaryState($contract, 'board', [], new RequestView('GET', '/v1/board', []), self::lookup($decider));
        $state->principal = $principal;

        $board = new MapsBoard(
            byName: ['first' => new MapsPart('seen', 1), 'second' => new MapsPart('hidden', 2)],
            lists: ['l' => [new MapsPart('listed', 3), new MapsPart('unlisted', 4)]],
        );
        $response = ['body' => ['kind' => 'ref', 'schema' => 'Board'], 'shape' => 'object'];
        $written = FieldRights::output($state, ['body' => ['schema' => 'Board'], 'shape' => 'object'], WireCodec::encodeBody($contract, $response, $board));

        return json_encode($written, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES);
    }

    /** @return array{id: string, ownerId: string, effort: int} */
    private static function task(): array
    {
        return ['id' => 'a', 'ownerId' => 'me', 'effort' => 3];
    }

    /** @param array<string, mixed> $holder */
    private static function visibleEffort(string $operationId, array $holder, ?object $principal, Decider $decider): mixed
    {
        $state = new BoundaryState(ApiContract::of(OutputDoubtContract::class), $operationId, [], new RequestView('GET', '/v1/tasks/a', []), self::lookup($decider));
        $state->principal = $principal;

        return FieldRights::output($state, ['body' => ['schema' => 'Task'], 'shape' => 'object'], (object) $holder);
    }

    /**
     * A decider of one right that notes the subject id of each question, null without subject.
     *
     * @param \ArrayObject<int, mixed> $askedIds
     * @param ?\Closure(mixed): bool $allows every question when null
     */
    private static function recordingDecider(\ArrayObject $askedIds, ?\Closure $allows = null, string $right = 'tasks.readEffort'): Decider
    {
        return new class ($askedIds, $allows, $right) implements Decider {
            /**
             * @param \ArrayObject<int, mixed> $askedIds
             * @param ?\Closure(mixed): bool $allows
             */
            public function __construct(private readonly \ArrayObject $askedIds, private readonly ?\Closure $allows, private readonly string $right)
            {
            }

            public function names(): array
            {
                return [$this->right];
            }

            public function decide(RequirementRequest $request): Decision
            {
                $id = $request->subject()?->id;
                $this->askedIds->append($id);

                if ($this->allows === null || ($this->allows)($id)) {
                    return new Decision\Allowed();
                }

                return new Decision\Denied(new Denial('api.forbidden'));
            }
        };
    }

    private static function visibleTask(string $operationId, Decider $decider): mixed
    {
        $state = new BoundaryState(ApiContract::of(TypedParamsContract::class), $operationId, [], new RequestView('GET', '/v1/tasks/1', []), self::lookup($decider));
        $state->principal = new \stdClass();
        $task = (object) ['taskId' => 't1', 'effort' => 3, 'title' => 'Write'];

        return FieldRights::output($state, ['body' => ['schema' => 'Task'], 'shape' => 'object'], $task);
    }

    // Allows `roles` when its params let an editor in.
    private static function editorDecider(): Decider
    {
        return new class () implements Decider {
            public function names(): array
            {
                return ['roles'];
            }

            public function decide(RequirementRequest $request): Decision
            {
                $params = $request->params();
                if ($params instanceof TypedParamsRoles && in_array('editor', $params->allowed, true)) {
                    return new Decision\Allowed();
                }

                return new Decision\Denied(new Denial('api.forbidden'));
            }
        };
    }

    // Allows `roles` for the field `/title` only, whatever the params.
    private static function titleDecider(): Decider
    {
        return new class () implements Decider {
            public function names(): array
            {
                return ['roles'];
            }

            public function decide(RequirementRequest $request): Decision
            {
                $purpose = $request->purpose();
                if ($purpose instanceof Purpose\Field && $purpose->pointer === '/title') {
                    return new Decision\Allowed();
                }

                return new Decision\Denied(new Denial('api.forbidden'));
            }
        };
    }

    // A lookup whose only decider is `$decider`.
    private static function lookup(Decider $decider): HookLookup
    {
        return new class ($decider) implements HookLookup {
            public function __construct(private readonly Decider $decider)
            {
            }

            public function authenticateHook(ApiContract $contract, string $identity): AuthenticateHook
            {
                throw new \LogicException('not called by an output field right');
            }

            public function deciders(ApiContract $contract): iterable
            {
                return [$this->decider];
            }

            public function scopeResolvers(ApiContract $contract): iterable
            {
                return [];
            }

            public function unexpectedErrorListener(ApiContract $contract): ?UnexpectedErrorListener
            {
                return null;
            }

            public function logger(): LoggerInterface
            {
                return new NullLogger();
            }

            public function isAccessDenial(\Throwable $failure): bool
            {
                return false;
            }

            public function isNotFoundDenial(\Throwable $failure): bool
            {
                return false;
            }
        };
    }
}
