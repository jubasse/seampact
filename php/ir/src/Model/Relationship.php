<?php

// Generated from packages/core/spec/schemas/ir by scripts/ir-models for IR revision 6. Do not edit.
// Regenerate: node --import ./scripts/ir-models/register.ts scripts/ir-models/cli.ts --write

declare(strict_types=1);

namespace Seampact\Ir\Model;

/** A relationship of a resource (invariants ir.relationship.field and ir.relationship.target): 'field' is the optional item property that carries the related records, a list for 'many', nullable otherwise. */
final readonly class Relationship
{
    /**
     * @param string $name
     * @param string $field
     * @param bool $many
     * @param RelationshipTarget $target
     * @param Origin $origin
     */
    public function __construct(
        public string $name,
        public string $field,
        public bool $many,
        public RelationshipTarget $target,
        public Origin $origin,
    ) {
    }

    public static function fromJson(mixed $value): self
    {
        $members = IrHydration::object($value, 'Relationship');

        return new self(
            name: IrHydration::string(IrHydration::required($members, 'name', 'Relationship'), 'Relationship.name'),
            field: IrHydration::string(IrHydration::required($members, 'field', 'Relationship'), 'Relationship.field'),
            many: IrHydration::boolean(IrHydration::required($members, 'many', 'Relationship'), 'Relationship.many'),
            target: RelationshipTarget::fromJson(IrHydration::required($members, 'target', 'Relationship')),
            origin: Origin::fromJson(IrHydration::required($members, 'origin', 'Relationship')),
        );
    }

    public function toJson(): \stdClass
    {
        $json = new \stdClass();
        $json->{'name'} = $this->name;
        $json->{'field'} = $this->field;
        $json->{'many'} = $this->many;
        $json->{'target'} = $this->target->toJson();
        $json->{'origin'} = $this->origin->toJson();
        return $json;
    }
}
