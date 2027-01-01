<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\TestCase;
use Seampact\Codegen\Runtime\ApiContract;
use Seampact\Codegen\Runtime\BoundaryFailure;
use Seampact\Codegen\Runtime\WireCodec;

/** Maps, date-times and opaque values between the wire and the generated PHP types. */
final class WireCodecTest extends TestCase
{
    private const OPAQUE = ['kind' => 'opaque', 'reason' => 'any webhook payload'];

    /** @return iterable<string, array{string, string}> */
    public static function dateTimes(): iterable
    {
        yield 'no fraction' => ['2026-10-27T08:30:00+02:00', '2026-10-27T08:30:00+02:00'];
        yield 'trailing zeros dropped' => ['2026-10-27T08:30:00.120+02:00', '2026-10-27T08:30:00.12+02:00'];
        yield 'one digit' => ['2026-10-27T08:30:00.500+00:00', '2026-10-27T08:30:00.5+00:00'];
        yield 'microseconds kept' => ['2026-10-27T08:30:00.000001+00:00', '2026-10-27T08:30:00.000001+00:00'];
        yield 'offset with seconds in UTC' => ['2026-10-27T08:30:00.5+02:00:30', '2026-10-27T06:29:30.5+00:00'];
    }

    #[DataProvider('dateTimes')]
    public function testADateTimeIsWrittenWithoutTrailingZerosInItsFraction(string $held, string $written): void
    {
        $type = ['kind' => 'scalar', 'type' => 'string', 'format' => 'date-time'];

        self::assertSame($written, WireCodec::encode(ApiContract::of(ThrottledContract::class), $type, new \DateTimeImmutable($held)));
    }

    public function testAnEmptyTableAndAnEmptyObjectAreWrittenAsBracesAndAnEmptyListAsBrackets(): void
    {
        $contract = ApiContract::of(OpaqueMembersContract::class);
        $json = static fn (mixed $written): string => json_encode($written, JSON_THROW_ON_ERROR);

        self::assertSame('{}', $json(WireCodec::encodeBody($contract, ['shape' => 'table', 'body' => self::OPAQUE], [])));
        self::assertSame('[]', $json(WireCodec::encodeBody($contract, ['shape' => 'list', 'body' => self::OPAQUE], [])));
        self::assertSame('{"payload":null,"meta":{}}', $json(WireCodec::encode($contract, ['kind' => 'ref', 'schema' => 'event'], new OpaqueMembersEvent(null, new \stdClass()))));
    }

    public function testANullOpaqueValueThatIsNotNullableIsABoundaryFailure(): void
    {
        $this->expectException(BoundaryFailure::class);

        WireCodec::encode(ApiContract::of(ThrottledContract::class), self::OPAQUE, null);
    }

    public function testANullOpaqueItemThatIsNotNullableIsABoundaryFailure(): void
    {
        $this->expectException(BoundaryFailure::class);

        WireCodec::encode(ApiContract::of(ThrottledContract::class), ['kind' => 'array', 'items' => self::OPAQUE], [1, null]);
    }

    public function testANullableOpaqueValueWritesNull(): void
    {
        $contract = ApiContract::of(ThrottledContract::class);

        self::assertNull(WireCodec::encode($contract, self::OPAQUE + ['nullable' => true], null));
        self::assertSame([1, null], WireCodec::encode($contract, ['kind' => 'array', 'items' => self::OPAQUE + ['nullable' => true]], [1, null]));
        self::assertSame([null], WireCodec::encode($contract, self::OPAQUE, [null]));
    }

    public function testAnAppResourceWritesTheWireOfAPlainRecordOfTheSameValues(): void
    {
        $contract = ApiContract::of(OpaqueMembersContract::class);
        $event = ['kind' => 'ref', 'schema' => 'event'];
        $model = (object) ['payload' => null, 'meta' => ['a' => 1]];

        self::assertEquals(
            WireCodec::encode($contract, $event, new OpaqueMembersEvent(null, ['a' => 1])),
            WireCodec::encode($contract, $event, new OpaqueMembersResource($model)),
        );
    }

    public function testAnObjectMemberTakesNullOnlyWhereItsOpaqueTypeIsNullable(): void
    {
        $contract = ApiContract::of(OpaqueMembersContract::class);
        $event = ['kind' => 'ref', 'schema' => 'event'];

        $written = WireCodec::encode($contract, $event, new OpaqueMembersEvent(null, ['a' => 1]));

        self::assertInstanceOf(\stdClass::class, $written);
        self::assertNull($written->payload);
        self::assertSame(['a' => 1], $written->meta);

        $this->expectException(BoundaryFailure::class);

        WireCodec::encode($contract, $event, new OpaqueMembersEvent(1, null));
    }

    public function testTheValuesOfAMapAreWrittenByTheirSchemaWithTheirKeysInOrder(): void
    {
        $parts = ['b' => new MapsPart('p1', 1), '0' => new MapsPart('p2')];

        self::assertSame('{"b":{"partId":"p1","x/y":1},"0":{"partId":"p2"}}', self::writtenAsRef('Parts', $parts));
    }

    public function testAMapKeyedByNumbersIsAnObjectAndAnEmptyMapIsBraces(): void
    {
        self::assertSame('{"0":{"partId":"p1"},"1":{"partId":"p2"}}', self::writtenAsRef('Parts', [new MapsPart('p1'), new MapsPart('p2')]));
        self::assertSame('{}', self::writtenAsRef('Parts', []));
    }

    public function testMapsOfMapsListsOfMapsAndMapsOfListsAreWrittenAtEveryDepth(): void
    {
        $part = new MapsPart('p1', 1);
        $board = new MapsBoard(byName: [], grid: ['a' => ['b' => $part], 'empty' => []], lists: ['l' => [$part], 'none' => []], listOfMaps: [['k' => $part], []]);

        self::assertSame(
            '{"byName":{},"grid":{"a":{"b":{"partId":"p1","x/y":1}},"empty":{}},"lists":{"l":[{"partId":"p1","x/y":1}],"none":[]},"listOfMaps":[{"k":{"partId":"p1","x/y":1}},{}]}',
            self::writtenAsRef('Board', $board),
        );
    }

    public function testAMapValueTakesTheWireFormatOfItsScalarAndKeepsNull(): void
    {
        $dates = ['set' => new \DateTimeImmutable('2026-10-27T08:30:00.500+02:00'), 'unset' => null];

        self::assertSame('{"set":"2026-10-27T08:30:00.5+02:00","unset":null}', self::writtenAsRef('Dates', $dates));
    }

    public function testAValueThatIsNoArrayForAMapIsABoundaryFailure(): void
    {
        $this->expectException(BoundaryFailure::class);

        self::writtenAsRef('Parts', new \ArrayObject([]));
    }

    public function testTheValuesOfAMapOfARequestAreReadByTheirSchemaUnderTheirKeys(): void
    {
        $body = json_decode('{"byName":{"b":{"partId":"p1","x/y":1},"0":{"partId":"p2"}},"grid":{"a":{"b":{"partId":"p3"}},"empty":{}},"dates":{"set":"2026-10-27T08:30:00+02:00","unset":null},"lists":{"l":[{"partId":"p4"}]},"listOfMaps":[{"k":{"partId":"p5"}}]}', flags: JSON_THROW_ON_ERROR);

        $board = WireCodec::decode(ApiContract::of(MapsContract::class), ['kind' => 'ref', 'schema' => 'Board'], $body);

        self::assertEquals(
            new MapsBoard(
                byName: ['b' => new MapsPart('p1', 1), '0' => new MapsPart('p2')],
                grid: ['a' => ['b' => new MapsPart('p3')], 'empty' => []],
                dates: ['set' => new \DateTimeImmutable('2026-10-27T08:30:00+02:00'), 'unset' => null],
                lists: ['l' => [new MapsPart('p4')]],
                listOfMaps: [['k' => new MapsPart('p5')]],
            ),
            $board,
        );
        self::assertInstanceOf(MapsBoard::class, $board);
        self::assertSame(['b', 0], array_keys($board->byName));
    }

    private static function writtenAsRef(string $schemaId, mixed $value): string
    {
        $written = WireCodec::encode(ApiContract::of(MapsContract::class), ['kind' => 'ref', 'schema' => $schemaId], $value);

        return json_encode($written, JSON_THROW_ON_ERROR | JSON_UNESCAPED_SLASHES);
    }
}
