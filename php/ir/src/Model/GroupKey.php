<?php

// Generated from packages/core/spec/schemas/ir by scripts/ir-models for IR revision 6. Do not edit.
// Regenerate: node --import ./scripts/ir-models/register.ts scripts/ir-models/cli.ts --write

declare(strict_types=1);

namespace Seampact\Ir\Model;

/** The member name of a group template: a slot or a text template over slots. */
abstract readonly class GroupKey
{
    /** The tag member 'kind': it picks the variant. */
    abstract public function tag(): string;

    abstract public function toJson(): \stdClass;

    public static function fromJson(mixed $value): self
    {
        $members = IrHydration::object($value, 'GroupKey');
        $tag = IrHydration::unionTag($members, 'kind', 'GroupKey');

        return match ($tag) {
            'slot' => SlotGroupKey::fromJson($members),
            'text' => TextGroupKey::fromJson($members),
            default => new GroupKeyUnknown($tag, $members),
        };
    }
}
