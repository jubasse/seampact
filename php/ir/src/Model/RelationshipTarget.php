<?php

// Generated from packages/core/spec/schemas/ir by scripts/ir-models for IR revision 6. Do not edit.
// Regenerate: node --import ./scripts/ir-models/register.ts scripts/ir-models/cli.ts --write

declare(strict_types=1);

namespace Seampact\Ir\Model;

/** The collection a relationship points to, self-contained so a target reads no other operation; 'memberPath' is the member url path, absent when the api has no member 'get' of the target. */
final readonly class RelationshipTarget
{
    /**
     * @param string $type The '$collection' value of the target.
     * @param string $idParam
     * @param string $idProperty
     * @param TypeUse $item
     * @param string|null $memberPath
     */
    public function __construct(
        public string $type,
        public string $idParam,
        public string $idProperty,
        public TypeUse $item,
        public ?string $memberPath = null,
    ) {
    }

    public static function fromJson(mixed $value): self
    {
        $members = IrHydration::object($value, 'RelationshipTarget');

        return new self(
            type: IrHydration::string(IrHydration::required($members, 'type', 'RelationshipTarget'), 'RelationshipTarget.type'),
            idParam: IrHydration::string(IrHydration::required($members, 'idParam', 'RelationshipTarget'), 'RelationshipTarget.idParam'),
            idProperty: IrHydration::string(IrHydration::required($members, 'idProperty', 'RelationshipTarget'), 'RelationshipTarget.idProperty'),
            item: TypeUse::fromJson(IrHydration::required($members, 'item', 'RelationshipTarget')),
            memberPath: IrHydration::optional($members, 'memberPath', static fn (mixed $item): string => IrHydration::string($item, 'RelationshipTarget.memberPath')),
        );
    }

    public function toJson(): \stdClass
    {
        $json = new \stdClass();
        $json->{'type'} = $this->type;
        $json->{'idParam'} = $this->idParam;
        $json->{'idProperty'} = $this->idProperty;
        $json->{'item'} = $this->item->toJson();
        if ($this->memberPath !== null) {
            $json->{'memberPath'} = $this->memberPath;
        }
        return $json;
    }
}
