<?php

declare(strict_types=1);

namespace Seampact\Symfony\Tests;

use PHPUnit\Framework\TestCase;
use Seampact\Behaviour\Native\Schemas\GetTasksBatchInput;
use Seampact\Behaviour\Native\Symfony\TasksContract;
use Seampact\Codegen\Runtime\ApiContract;
use Seampact\Codegen\Runtime\WireCodec;
use Seampact\Hooks\Field;

/** A member both optional and nullable, in the generated getTasksBatch body of `fixtures/behaviour/contract`: what the handler's typed input holds for an absent key, a null and a value. */
final class AbsentVersusNullTest extends TestCase
{
    public function testAnAbsentMemberReachesTheHandlerAsAbsentAndAnExplicitNullAsNull(): void
    {
        $contract = ApiContract::of(TasksContract::class);
        $note = static function (string $json) use ($contract): Field {
            $body = WireCodec::decode($contract, ['kind' => 'ref', 'schema' => 'GetTasksBatchInput'], json_decode($json, false, 512, JSON_THROW_ON_ERROR));
            self::assertInstanceOf(GetTasksBatchInput::class, $body);

            return $body->note;
        };

        self::assertEquals(Field::absent(), $note('{"ids":[]}'));
        self::assertEquals(Field::ofNull(), $note('{"ids":[],"note":null}'));
        self::assertEquals(Field::of('x'), $note('{"ids":[],"note":"x"}'));
    }
}
