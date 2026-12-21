<?php

declare(strict_types=1);

namespace Seampact\Codegen\Runtime;

/**
 * The relationship slots of a success body (grammar 13) on an operation with the include parameter: the relationship
 * fields leave the primary records, each requested relationship is rendered with the format's `relationship` and
 * `identifier` templates (`$relationships`, `$itemRelationships`, `$linkage`), and the distinct related records go to
 * `$included`. A requested relationship whose field the handler left out is a boundary failure.
 */
final class RelationshipSlots
{
    public const RELATIONSHIPS_SLOT = 'relationships';
    public const ITEM_RELATIONSHIPS_SLOT = 'itemRelationships';
    public const INCLUDED_SLOT = 'included';
    public const ITEM_COLLECTION_SLOT = 'itemCollection';
    public const LINKAGE_SLOT = 'linkage';
    private const NULL_ABSENT = 'null';
    private const KEY_SEPARATOR = "\0";

    private function __construct()
    {
    }

    /**
     * The relationship fields of the operation's resource, which leave its records; none on an operation without the
     * include parameter, where they are ordinary optional fields.
     *
     * @return list<string>
     */
    public static function fields(BoundaryState $state): array
    {
        $operation = $state->contract->operation($state->operationId);
        if (Ir::map($operation, 'include') === []) {
            return [];
        }

        return self::fieldsOf(Ir::maps(Ir::map($operation, 'resource'), 'relationships'));
    }

    /**
     * `$record` without the members `$names`; a record of another kind as it is.
     *
     * @param list<string> $names
     */
    public static function without(mixed $record, array $names): mixed
    {
        if ($names === []) {
            return $record;
        }
        if (is_array($record)) {
            return array_diff_key($record, array_fill_keys($names, true));
        }
        if (!$record instanceof \stdClass) {
            return $record;
        }

        $without = clone $record;
        foreach ($names as $name) {
            unset($without->{$name});
        }

        return $without;
    }

    /**
     * Refuses a primary record, encoded and not yet projected, that leaves out the field of a requested relationship:
     * the handler gives `[]` for an empty to-many and `null` for an empty to-one.
     *
     * @param list<mixed> $records
     */
    public static function requireRequestedFields(BoundaryState $state, array $records): void
    {
        foreach (self::requestedRelationships($state) ?? [] as $relationship) {
            $field = Ir::string($relationship, 'field') ?? '';
            foreach ($records as $record) {
                if (!self::holds($record, $field)) {
                    $name = Ir::string($relationship, 'name') ?? '';
                    $empty = Ir::true($relationship, 'many') ? '[]' : 'null';

                    throw new BoundaryFailure(
                        new \LogicException("seampact: the handler of operation '{$state->operationId}' left out the relationship '{$name}' the request includes; give its field '{$field}', {$empty} when it has none."),
                        "the handler left out the requested relationship '{$name}'",
                    );
                }
            }
        }
    }

    /**
     * The value of `$relationships` (`$itemRelationships` for a page element) of one primary record, projected: one
     * member per requested relationship in name order; null when the request includes none.
     */
    public static function relationshipsOf(BoundaryState $state, mixed $record): ?\stdClass
    {
        $requested = self::requestedRelationships($state);
        if ($requested === null || $requested === []) {
            return null;
        }

        $format = $state->contract->format($state->operationId);
        $writeNulls = Ir::string($format, 'absent') === self::NULL_ABSENT;
        $relationships = new \stdClass();
        foreach ($requested as $relationship) {
            $name = Ir::string($relationship, 'name') ?? '';
            $linkage = self::linkage($state, $format, $relationship, self::member($record, Ir::string($relationship, 'field') ?? ''), $writeNulls);
            $rendered = Templates::render($format['relationship'] ?? null, [self::LINKAGE_SLOT => $linkage], $writeNulls);
            if (!$rendered->present) {
                throw new \LogicException("seampact: the format's 'relationship' template rendered nothing for '{$name}'; regenerate the api, whose generation refuses a template that does not write \$linkage.");
            }
            $relationships->{$name} = $rendered->value;
        }

        return $relationships;
    }

    /**
     * The value of `$included` and the slots each of its elements binds inside `$each`, from the primary records in
     * body order, projected: the distinct related records of every requested relationship, in name then linkage order,
     * first occurrence kept, without any record of the primary data. Null when the request carries no include parameter.
     *
     * @param list<mixed> $records
     * @return ?array{list<mixed>, list<array<string, mixed>>}
     */
    public static function included(BoundaryState $state, array $records): ?array
    {
        $requested = self::requestedRelationships($state);
        if ($requested === null) {
            return null;
        }

        $resource = Ir::map($state->contract->operation($state->operationId), 'resource');
        $seen = [];
        foreach ($records as $record) {
            $key = self::recordKey(Ir::string($resource, 'type') ?? '', $record, Ir::string($resource, 'idProperty'));
            if ($key !== null) {
                $seen[$key] = true;
            }
        }

        $elements = [];
        $elementSlots = [];
        foreach ($records as $record) {
            foreach ($requested as $relationship) {
                $target = Ir::map($relationship, 'target');
                foreach (self::related($relationship, self::member($record, Ir::string($relationship, 'field') ?? '')) as $related) {
                    $key = self::recordKey(Ir::string($target, 'type') ?? '', $related, Ir::string($target, 'idProperty'));
                    if ($key !== null && isset($seen[$key])) {
                        continue;
                    }
                    if ($key !== null) {
                        $seen[$key] = true;
                    }

                    [$element, $slots] = self::includedElement($state, $target, $related);
                    $elements[] = $element;
                    $elementSlots[] = $slots;
                }
            }
        }

        return [$elements, $elementSlots];
    }

    /**
     * The identifier of each related record, `[]` for an empty to-many, `null` for an empty to-one.
     *
     * @param array<array-key, mixed> $format
     * @param array<array-key, mixed> $relationship
     */
    private static function linkage(BoundaryState $state, array $format, array $relationship, mixed $value, bool $writeNulls): mixed
    {
        $target = Ir::map($relationship, 'target');
        $identifiers = array_map(
            static fn (mixed $related): mixed => self::identifier($state, $format, $target, $related, $writeNulls),
            self::related($relationship, $value),
        );

        return Ir::true($relationship, 'many') ? $identifiers : ($identifiers[0] ?? null);
    }

    /**
     * @param array<array-key, mixed> $format
     * @param array<array-key, mixed> $target
     */
    private static function identifier(BoundaryState $state, array $format, array $target, mixed $related, bool $writeNulls): mixed
    {
        $record = self::without($related, self::targetFields($state->contract, $target));
        $slots = [
            ResourceIris::COLLECTION_SLOT => Ir::string($target, 'type'),
            ...ResourceIris::recordSlotsOf($record, Ir::string($target, 'idProperty'), ResourceIris::ID_SLOT, ResourceIris::FIELDS_SLOT),
        ];
        $memberUrl = self::targetMemberUrl($state, $target, $record);
        if ($memberUrl !== null) {
            $slots[ResourceIris::SELF_SLOT] = $memberUrl;
        }

        $rendered = Templates::render($format['identifier'] ?? null, $slots, $writeNulls);
        if (!$rendered->present) {
            throw new \LogicException("seampact: the format's 'identifier' template rendered nothing for a record of '" . (Ir::string($target, 'type') ?? '') . "'; regenerate the api.");
        }

        return $rendered->value;
    }

    /**
     * An included record without its own relationship fields, and the slots it binds inside `$each`.
     *
     * @param array<array-key, mixed> $target
     * @return array{mixed, array<string, mixed>}
     */
    private static function includedElement(BoundaryState $state, array $target, mixed $related): array
    {
        $element = self::without($related, self::targetFields($state->contract, $target));
        $slots = [
            self::ITEM_COLLECTION_SLOT => Ir::string($target, 'type'),
            ...ResourceIris::recordSlotsOf($element, Ir::string($target, 'idProperty'), ResourceIris::ITEM_ID_SLOT, ResourceIris::ITEM_FIELDS_SLOT),
        ];
        $memberUrl = self::targetMemberUrl($state, $target, $element);
        if ($memberUrl !== null) {
            $slots[ResourceIris::ITEM_SELF_SLOT] = $memberUrl;
        }

        return [$element, $slots];
    }

    /**
     * The requested relationships of the operation in name order: an empty list for an empty include parameter, null
     * when the request carries none or the operation has no include parameter.
     *
     * @return ?list<array<array-key, mixed>>
     */
    private static function requestedRelationships(BoundaryState $state): ?array
    {
        $operation = $state->contract->operation($state->operationId);
        $param = Ir::string(Ir::map($operation, 'include'), 'param');
        $requested = $param === null ? null : ($state->query[$param] ?? null);
        if (!is_array($requested)) {
            return null;
        }

        return array_values(array_filter(
            Ir::maps(Ir::map($operation, 'resource'), 'relationships'),
            static fn (array $relationship): bool => in_array(Ir::string($relationship, 'name'), $requested, true),
        ));
    }

    /**
     * The related records a relationship field holds, in linkage order.
     *
     * @param array<array-key, mixed> $relationship
     * @return list<mixed>
     */
    private static function related(array $relationship, mixed $value): array
    {
        if (Ir::true($relationship, 'many')) {
            return is_array($value) ? array_values($value) : [];
        }

        return $value === null ? [] : [$value];
    }

    /**
     * The relationship fields of a target's own resource, the api's resource of that type, which leave the target's
     * records in `identifier` and `$included`.
     *
     * @param array<array-key, mixed> $target
     * @return list<string>
     */
    private static function targetFields(ApiContract $contract, array $target): array
    {
        $type = Ir::string($target, 'type');
        $fields = [];
        foreach ($contract->operationIds() as $operationId) {
            $resource = Ir::map($contract->operation($operationId), 'resource');
            if (Ir::string($resource, 'type') === $type) {
                array_push($fields, ...self::fieldsOf(Ir::maps($resource, 'relationships')));
            }
        }

        return array_values(array_unique($fields));
    }

    /**
     * @param list<array<array-key, mixed>> $relationships
     * @return list<string>
     */
    private static function fieldsOf(array $relationships): array
    {
        return array_map(static fn (array $relationship): string => Ir::string($relationship, 'field') ?? '', $relationships);
    }

    /**
     * The member URL of a related record, from its target's member path; null when the target has none.
     *
     * @param array<array-key, mixed> $target
     */
    private static function targetMemberUrl(BoundaryState $state, array $target, mixed $record): ?string
    {
        $path = Ir::string($target, 'memberPath');
        $idParam = Ir::string($target, 'idParam');
        if ($path === null || $idParam === null) {
            return null;
        }

        return ResourceIris::memberUrlAt($state, ['path' => $path, 'idParam' => $idParam], self::member($record, Ir::string($target, 'idProperty') ?? ''));
    }

    /** The dedup key of a record: its collection value and its id as text; null for a record without an id. */
    private static function recordKey(string $collection, mixed $record, ?string $idProperty): ?string
    {
        $id = $idProperty === null ? null : self::member($record, $idProperty);

        return is_scalar($id) ? $collection . self::KEY_SEPARATOR . (string) $id : null;
    }

    private static function holds(mixed $record, string $field): bool
    {
        return match (true) {
            $record instanceof \stdClass => property_exists($record, $field),
            is_array($record) => array_key_exists($field, $record),
            default => true,
        };
    }

    private static function member(mixed $record, string $name): mixed
    {
        return match (true) {
            $record instanceof \stdClass => $record->{$name} ?? null,
            is_array($record) => $record[$name] ?? null,
            default => null,
        };
    }
}
