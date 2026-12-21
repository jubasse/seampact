<?php

// Generated from packages/core/spec/schemas/ir by scripts/ir-models for IR revision 6. Do not edit.
// Regenerate: node --import ./scripts/ir-models/register.ts scripts/ir-models/cli.ts --write

declare(strict_types=1);

namespace Seampact\Ir\Model;

/** The collection or single it belongs to. */
final readonly class OperationResource
{
    /**
     * @param string $type
     * @param string|null $idParam
     * @param string|null $idProperty
     * @param list<Relationship>|null $relationships The records the resource refers to, sorted by name; absent when there is none (ADR 0004 section 7).
     */
    public function __construct(
        public string $type,
        public ?string $idParam = null,
        public ?string $idProperty = null,
        public ?array $relationships = null,
    ) {
    }

    public static function fromJson(mixed $value): self
    {
        $members = IrHydration::object($value, 'OperationResource');

        return new self(
            type: IrHydration::string(IrHydration::required($members, 'type', 'OperationResource'), 'OperationResource.type'),
            idParam: IrHydration::optional($members, 'idParam', static fn (mixed $item): string => IrHydration::string($item, 'OperationResource.idParam')),
            idProperty: IrHydration::optional($members, 'idProperty', static fn (mixed $item): string => IrHydration::string($item, 'OperationResource.idProperty')),
            relationships: IrHydration::optional($members, 'relationships', static fn (mixed $item): array => IrHydration::listOf($item, 'OperationResource.relationships', static fn (mixed $item): Relationship => Relationship::fromJson($item))),
        );
    }

    public function toJson(): \stdClass
    {
        $json = new \stdClass();
        $json->{'type'} = $this->type;
        if ($this->idParam !== null) {
            $json->{'idParam'} = $this->idParam;
        }
        if ($this->idProperty !== null) {
            $json->{'idProperty'} = $this->idProperty;
        }
        if ($this->relationships !== null) {
            $json->{'relationships'} = IrHydration::encodeList($this->relationships, static fn (Relationship $item): mixed => $item->toJson());
        }
        return $json;
    }
}
